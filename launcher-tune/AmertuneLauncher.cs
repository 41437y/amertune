// ============================================================================
// AmertuneLauncher.cs - lanceur léger d'amertune, par 41437 et Claude (son apparence : Theme.cs).
// WinForms .NET Framework 4.8, compilé par le csc.exe livré
// avec Windows (voir build-launcher.ps1).
//
//  - choix du dossier du jeu (game-dir.txt) ;
//  - choix de l'exe selon la famille de processeur (bin\larp-<famille>.exe) ;
//  - réglages rapides : console Series S/X, upscaler, qualité, netteté,
//    génération d'images ;
//  - verrous mémoire vidéo 6 Go / 8 Go (mêmes réglages qu'AMER) ;
//  - téléchargement vérifié (SHA-256) des DLL DLSS / Streamline / FSR /
//    MFG Unlocker, jamais redistribuées (code repris d'AMER, GPL v3) ;
//  - raccourci de lancement : .cmd sur mesure (applis à fermer, Discord,
//    plan d'alimentation, intro, lancement direct) ;
//  - variables en plus dans amertune-env.ini (NOM=valeur, une par ligne) ;
//  - compilation des shaders sans afficher le jeu (LARP_PRELOAD, comme AMER) ;
//  - benchmark : la même séquence rejouée plusieurs fois, dans son propre dossier ;
//  - se ferme dès que la fenêtre du jeu apparaît ;
//  - après un plantage, propose un rapport (Report.cs).
//
// Licence : GNU GPL v3 ou ultérieure, comme AMER.
// ============================================================================
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Net;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;

[assembly: AssemblyTitle("Amertune Launcher")]
[assembly: AssemblyProduct("amertune")]
[assembly: AssemblyCompany("41437")]
[assembly: AssemblyCopyright("GPL-3.0-or-later - 41437, d'après AMER (Moriz Brasco) et larp")]
[assembly: AssemblyVersion("1.0.0.0")]
[assembly: AssemblyFileVersion("1.0.0.0")]

namespace Amertune
{
    static class Program
    {
        [DllImport("user32.dll")]
        private static extern bool SetProcessDPIAware();

        [STAThread]
        static void Main(string[] args)
        {
            AppDomain.CurrentDomain.UnhandledException += (s, e) => Crash(e.ExceptionObject as Exception);
            Application.ThreadException += (s, e) => Crash(e.Exception);
            Application.SetUnhandledExceptionMode(UnhandledExceptionMode.CatchException);
            try { SetProcessDPIAware(); } catch { }
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            if (args.Length > 0 && args[0] == AfterGame.Option)
            {
                // Une panne ici ne doit pas s'ajouter à celle du jeu : elle est notée, rien ne s'affiche.
                try { AfterGame.Run(LauncherForm.FindRoot(), args); }
                catch (Exception ex) { Note(ex); }
                return;
            }
            if (args.Length > 0 && args[0] == NativeStart.Option)
            {
                // Une panne ici rend la main au classique.
                try { Environment.ExitCode = NativeStart.Run(LauncherForm.FindRoot()); }
                catch (Exception ex) { Note(ex); Environment.ExitCode = Native.Classic; }
                return;
            }
            try { Application.Run(new LauncherForm()); }
            catch (Exception ex) { Crash(ex); }
        }

        private static void Note(Exception ex)
        {
            string file = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "amertune-launcher-erreur.txt");
            try { File.WriteAllText(file, DateTime.Now.ToString("s") + Environment.NewLine + ex, Encoding.UTF8); } catch { }
        }

        /// Toute erreur imprévue est écrite dans amertune-launcher-erreur.txt et affichée, au lieu d'une fermeture muette.
        private static void Crash(Exception ex)
        {
            string text = (ex == null ? "?" : ex.ToString());
            string file = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "amertune-launcher-erreur.txt");
            try { File.WriteAllText(file, DateTime.Now.ToString("s") + Environment.NewLine + text, Encoding.UTF8); } catch { }
            try { MessageBox.Show(text, "Amertune - erreur", MessageBoxButtons.OK, MessageBoxIcon.Error); } catch { }
            Environment.Exit(1);
        }
    }

    // ------------------------------------------------------------------------
    // Textes : français si Windows est en français, anglais sinon.
    // ------------------------------------------------------------------------
    static class L
    {
        public static readonly bool Fr = CultureInfo.CurrentUICulture.TwoLetterISOLanguageName == "fr";
        public static string T(string fr, string en) { return Fr ? fr : en; }
    }

    // ------------------------------------------------------------------------
    // Processeur : familles et détection
    // ------------------------------------------------------------------------
    sealed class CpuFamily
    {
        public string Id, Label;
        public CpuFamily(string id, string label) { Id = id; Label = label; }
        public override string ToString() { return Label; }
    }

    static class Cpu
    {
        [DllImport("kernel32.dll")]
        private static extern bool IsProcessorFeaturePresent(uint feature);

        private const uint PF_AVX2 = 40;
        private const uint PF_AVX512F = 41;

        public static readonly CpuFamily[] Families =
        {
            new CpuFamily("x86-64-v2", L.T("Générique (x86-64-v2, tout processeur)", "Generic (x86-64-v2, any CPU)")),
            new CpuFamily("x86-64-v3", L.T("AVX2 (x86-64-v3 : Intel 4e gén.+, AMD Zen 1 à 3)", "AVX2 (x86-64-v3: Intel 4th gen+, AMD Zen 1-3)")),
            new CpuFamily("x86-64-v4", L.T("AVX-512 (x86-64-v4)", "AVX-512 (x86-64-v4)")),
            new CpuFamily("znver4", L.T("AMD Zen 4 / Zen 5 (Ryzen 7000+)", "AMD Zen 4 / Zen 5 (Ryzen 7000+)")),
            new CpuFamily("alderlake", L.T("Intel Alder / Raptor Lake (12e à 14e gén.)", "Intel Alder / Raptor Lake (12th-14th gen)")),
        };

        public static string Name = "?";
        public static string Vendor = "";
        public static int FamilyNum = -1, Model = -1;
        public static bool Avx2, Avx512;

        // Alder Lake, Alder Lake-N, Raptor Lake (modèles de la famille 6).
        private static readonly int[] AlderModels = { 0x97, 0x9A, 0xBE, 0xB7, 0xBA, 0xBF };

        public static bool IsAmd { get { return Vendor.IndexOf("AMD", StringComparison.OrdinalIgnoreCase) >= 0; } }
        public static bool IsIntel { get { return Vendor.IndexOf("Intel", StringComparison.OrdinalIgnoreCase) >= 0; } }

        public static void Detect()
        {
            try
            {
                using (RegistryKey k = Registry.LocalMachine.OpenSubKey(@"HARDWARE\DESCRIPTION\System\CentralProcessor\0"))
                {
                    if (k != null)
                    {
                        Name = ((k.GetValue("ProcessorNameString") as string) ?? "?").Trim();
                        Vendor = ((k.GetValue("VendorIdentifier") as string) ?? "").Trim();
                        string id = (k.GetValue("Identifier") as string) ?? "";
                        Match m = Regex.Match(id, @"Family\s+(\d+)\s+Model\s+(\d+)", RegexOptions.IgnoreCase);
                        if (m.Success)
                        {
                            FamilyNum = int.Parse(m.Groups[1].Value, CultureInfo.InvariantCulture);
                            Model = int.Parse(m.Groups[2].Value, CultureInfo.InvariantCulture);
                        }
                    }
                }
            }
            catch { }
            try { Avx2 = IsProcessorFeaturePresent(PF_AVX2); } catch { }
            try { Avx512 = IsProcessorFeaturePresent(PF_AVX512F); } catch { }
        }

        public static string Recommended()
        {
            if (Supports("alderlake")) return "alderlake";
            if (Supports("znver4")) return "znver4";
            if (Avx512) return "x86-64-v4";
            if (Avx2) return "x86-64-v3";
            return "x86-64-v2";
        }

        public static bool Supports(string fam)
        {
            switch (fam)
            {
                case "alderlake": return IsIntel && FamilyNum == 6 && Array.IndexOf(AlderModels, Model) >= 0 && Avx2;
                case "znver4": return IsAmd && FamilyNum >= 25 && Avx512;
                case "x86-64-v4": return Avx512;
                case "x86-64-v3": return Avx2;
                default: return true;
            }
        }

        public static CpuFamily Find(string id)
        {
            foreach (CpuFamily f in Families) if (f.Id == id) return f;
            return null;
        }
    }

    // ------------------------------------------------------------------------
    // Carte graphique (DXGI), repris d'AMER
    // ------------------------------------------------------------------------
    static class Gpu
    {
        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct DXGI_ADAPTER_DESC1
        {
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Description;
            public uint VendorId, DeviceId, SubSysId, Revision;
            public UIntPtr DedicatedVideoMemory, DedicatedSystemMemory, SharedSystemMemory;
            public ulong AdapterLuid;
            public uint Flags;
        }

        [DllImport("dxgi.dll")]
        private static extern int CreateDXGIFactory1(ref Guid riid, out IntPtr ppFactory);

        [UnmanagedFunctionPointer(CallingConvention.StdCall)]
        private delegate int EnumAdapters1Delegate(IntPtr factory, uint index, out IntPtr adapter);

        [UnmanagedFunctionPointer(CallingConvention.StdCall)]
        private delegate int GetDesc1Delegate(IntPtr adapter, out DXGI_ADAPTER_DESC1 desc);

        public static string Name = "?";
        public static uint VendorId;
        public static ulong VramBytes;

        public static bool IsNvidia { get { return VendorId == 0x10DE; } }
        public static bool IsAmd { get { return VendorId == 0x1002; } }
        public static double VramGb { get { return VramBytes / (1024.0 * 1024.0 * 1024.0); } }
        public static bool IsAdaOrNewer
        {
            get { return IsNvidia && Regex.IsMatch(Name, @"\bRTX\s*(?:40|50|60)\d{2}\b|\bAda\b|\bBlackwell\b", RegexOptions.IgnoreCase); }
        }

        /// "6", "8" ou "off", comme le mode Auto d'AMER.
        public static string RecommendedVramLock()
        {
            if (VramBytes == 0) return "off";
            if (VramBytes <= 6800UL << 20) return "6";
            if (VramBytes <= 9200UL << 20) return "8";
            return "off";
        }

        [System.Runtime.ExceptionServices.HandleProcessCorruptedStateExceptions, System.Security.SecurityCritical]
        public static void Detect()
        {
            Guid iid = new Guid("770aae78-f26f-4dba-a829-253c83d1b387");
            IntPtr factory = IntPtr.Zero;
            try
            {
                if (CreateDXGIFactory1(ref iid, out factory) != 0 || factory == IntPtr.Zero) return;
                IntPtr vtbl = Marshal.ReadIntPtr(factory);
                var enumAdapters = (EnumAdapters1Delegate)Marshal.GetDelegateForFunctionPointer(Marshal.ReadIntPtr(vtbl, 12 * IntPtr.Size), typeof(EnumAdapters1Delegate));
                for (uint i = 0; i < 16; i++)
                {
                    IntPtr adapter;
                    if (enumAdapters(factory, i, out adapter) != 0 || adapter == IntPtr.Zero) break;
                    try
                    {
                        IntPtr aVtbl = Marshal.ReadIntPtr(adapter);
                        var getDesc = (GetDesc1Delegate)Marshal.GetDelegateForFunctionPointer(Marshal.ReadIntPtr(aVtbl, 10 * IntPtr.Size), typeof(GetDesc1Delegate));
                        DXGI_ADAPTER_DESC1 d;
                        if (getDesc(adapter, out d) == 0 && (d.Flags & 2) == 0)
                        {
                            ulong vram = d.DedicatedVideoMemory.ToUInt64();
                            if (vram > VramBytes)
                            {
                                Name = (d.Description ?? "GPU").Trim();
                                VendorId = d.VendorId;
                                VramBytes = vram;
                            }
                        }
                    }
                    finally { Marshal.Release(adapter); }
                }
            }
            catch { }
            finally { if (factory != IntPtr.Zero) Marshal.Release(factory); }
            try { GameVendorId = PickGameVendor(CardsByPreference()); } catch { }
            if (GameVendorId == 0) GameVendorId = VendorId;
        }

        /// Une carte telle que Windows la donne au jeu.
        public sealed class Card
        {
            public uint VendorId;
            public bool Software, D3D12;
        }

        /// Marque de la carte que le jeu prendra (create_host_device, larp-gpu) : la première
        /// carte « hautes performances » de Windows qui accepte Direct3D 12. Ce n'est pas
        /// toujours celle qui a le plus de mémoire. 0 : inconnue.
        public static uint GameVendorId;

        public static uint PickGameVendor(IEnumerable<Card> cards)
        {
            foreach (Card c in cards) if (!c.Software && c.D3D12) return c.VendorId;
            return 0;
        }

        [DllImport("d3d12.dll")]
        private static extern int D3D12CreateDevice(IntPtr adapter, int featureLevel, ref Guid riid, IntPtr device);

        [UnmanagedFunctionPointer(CallingConvention.StdCall)]
        private delegate int EnumAdapterByGpuPreferenceDelegate(IntPtr factory, uint index, int preference, ref Guid riid, out IntPtr adapter);

        [System.Runtime.ExceptionServices.HandleProcessCorruptedStateExceptions, System.Security.SecurityCritical]
        private static List<Card> CardsByPreference()
        {
            List<Card> cards = new List<Card>();
            Guid factory6 = new Guid("c1b6694f-ff09-44a9-b03c-77900a0a1d17"), adapter1 = new Guid("29038f61-3839-4626-91fd-086879011a05"), device = new Guid("189819f1-1db6-4b57-be54-1821339b85f7");
            IntPtr factory = IntPtr.Zero;
            try
            {
                if (CreateDXGIFactory1(ref factory6, out factory) != 0 || factory == IntPtr.Zero) return cards;
                var byPreference = (EnumAdapterByGpuPreferenceDelegate)Marshal.GetDelegateForFunctionPointer(Marshal.ReadIntPtr(Marshal.ReadIntPtr(factory), 29 * IntPtr.Size), typeof(EnumAdapterByGpuPreferenceDelegate));
                for (uint i = 0; i < 16; i++)
                {
                    IntPtr adapter;
                    if (byPreference(factory, i, 2, ref adapter1, out adapter) != 0 || adapter == IntPtr.Zero) break;
                    try
                    {
                        var getDesc = (GetDesc1Delegate)Marshal.GetDelegateForFunctionPointer(Marshal.ReadIntPtr(Marshal.ReadIntPtr(adapter), 10 * IntPtr.Size), typeof(GetDesc1Delegate));
                        DXGI_ADAPTER_DESC1 d;
                        if (getDesc(adapter, out d) != 0) continue;
                        Card c = new Card { VendorId = d.VendorId, Software = (d.Flags & 2) != 0 };
                        // Sans demander le périphérique : Windows dit seulement s'il pourrait le créer.
                        if (!c.Software) c.D3D12 = D3D12CreateDevice(adapter, 0xc000, ref device, IntPtr.Zero) >= 0;
                        cards.Add(c);
                    }
                    finally { Marshal.Release(adapter); }
                }
            }
            catch { }
            finally { if (factory != IntPtr.Zero) Marshal.Release(factory); }
            return cards;
        }
    }

    // ------------------------------------------------------------------------
    // Shaders selon la marque de la carte : bin\shader-variants\amd (corrigés pour les
    // cartes AMD) et \standard (les mêmes fichiers du pack de base). Le jeu lit
    // bin\shader-replace : le lanceur y met ceux de la carte.
    // ------------------------------------------------------------------------
    static class ShaderVariants
    {
        private const uint Amd = 0x1002;

        /// Met en place les fichiers de la carte `vendor` ; le nombre de fichiers changés.
        /// Sur AMD, les 12 shaders corrigés (deux tailles chacun). Ailleurs, ceux du pack de base,
        /// seulement là où se trouve un fichier AMD ou rien : un shader posé à la main reste.
        /// Un fichier déjà bon n'est pas touché, pas même sa date : rien n'est à recompiler.
        public static int Apply(string root, uint vendor, Func<bool> gameRunning)
        {
            string live = Path.Combine(root, @"bin\shader-replace");
            string amd = Path.Combine(root, @"bin\shader-variants\amd"), standard = Path.Combine(root, @"bin\shader-variants\standard");
            if (vendor == 0 || !Directory.Exists(live) || !Directory.Exists(amd) || !Directory.Exists(standard)) return 0;
            string from = vendor == Amd ? amd : standard;
            List<string> wanted = new List<string>();
            foreach (string f in Directory.GetFiles(from, "*.dxil", SearchOption.AllDirectories))
            {
                string rel = f.Substring(from.Length + 1), dst = Path.Combine(live, rel);
                if (Same(f, dst)) continue;
                if (vendor == Amd || !File.Exists(dst) || Same(Path.Combine(amd, rel), dst)) wanted.Add(rel);
            }
            if (wanted.Count == 0) return 0;
            if (gameRunning()) throw new IOException(L.T("le jeu est en cours. Ferme-le, puis rouvre le lanceur.", "the game is running. Close it, then open the launcher again."));
            foreach (string rel in wanted) Put(Path.Combine(from, rel), Path.Combine(live, rel));
            return wanted.Count;
        }

        private static bool Same(string a, string b)
        {
            if (!File.Exists(a) || !File.Exists(b) || new FileInfo(a).Length != new FileInfo(b).Length) return false;
            return File.ReadAllBytes(a).SequenceEqual(File.ReadAllBytes(b));
        }

        /// Copie à côté puis échange : le jeu ne voit jamais un fichier à moitié écrit.
        private static void Put(string src, string dst)
        {
            string tmp = dst + ".tmp";
            try
            {
                Directory.CreateDirectory(Path.GetDirectoryName(dst));
                File.Copy(src, tmp, true);
                File.SetAttributes(tmp, FileAttributes.Normal);
                if (File.Exists(dst))
                {
                    File.SetAttributes(dst, FileAttributes.Normal);
                    File.Replace(tmp, dst, null);
                }
                else File.Move(tmp, dst);
                File.SetLastWriteTimeUtc(dst, File.GetLastWriteTimeUtc(src));
            }
            finally { try { if (File.Exists(tmp)) File.Delete(tmp); } catch { } }
        }
    }

    // ------------------------------------------------------------------------
    // Réglages du lanceur (amertune-launcher.ini à côté du lanceur)
    // ------------------------------------------------------------------------
    sealed class Config
    {
        public string Mode = "classic";      // classic / native ; relu par le raccourci (ShortcutUpgrade.NativeBefore)
        public string Cpu = "auto";          // auto ou un identifiant de famille
        public string Console = "series-s";  // series-s / series-x
        public string Upscaler = "";         // dlss / fsr / off ("" = selon la carte)
        public string Scale = "0.667";
        public int Sharpening = 0;           // 0 à 10 (dixièmes)
        public string FrameGen = "off";      // off / 2x / 3x / 4x
        public string VramLock = "";         // 6 / 8 / off ("" = selon la carte)
        public bool SkipIntro = false;
        public string Resolution = "native";  // native ou LARGEURxHAUTEUR
        public bool OwnsDlc = false;
        public bool LauncherOnly = false;    // pas de raccourci : bouton Jouer dans le lanceur
        public bool AskReport = true;        // proposer un rapport après un plantage
        public string VramWarned = "";       // réglages pour lesquels l'avertissement 6 Go a été vu
        public int NativeFails = 0;          // départs du natif ratés de suite
        public bool NativeRam = false;       // le conseil de mémoire du natif a été vu
        public bool NativeStopped = false;   // la dernière partie native s'est arrêtée d'elle-même (code 4)
        public bool NativeSmall = false;     // « Essayer quand même » : natif sur une carte de 6 Go
        // Raccourci de lancement
        public string CutApps = "gamebar,xboxapp,widgets,phonelink,onedrive,edge,winupdate,search,telemetry";
        public bool TrimDiscord = true, PowerPlan = true, Bypass = true;

        public Config Copy() { return (Config)MemberwiseClone(); }

        /// Ce qui dépend de la carte et n'a pas encore été choisi.
        public void Fill()
        {
            if (VramLock == "") VramLock = Gpu.RecommendedVramLock();
            if (Upscaler == "") Upscaler = Gpu.IsNvidia ? "dlss" : "fsr";
            if (!Gpu.IsNvidia && Upscaler == "dlss") Upscaler = "fsr";
        }

        public static Config Load(string path)
        {
            Config c = new Config();
            if (!File.Exists(path)) return c;
            try
            {
                foreach (string raw in File.ReadAllLines(path, Encoding.UTF8))
                {
                    int eq = raw.IndexOf('=');
                    if (eq <= 0) continue;
                    string k = raw.Substring(0, eq).Trim().ToLowerInvariant();
                    string v = raw.Substring(eq + 1).Trim();
                    switch (k)
                    {
                        case "mode": c.Mode = v == "native" ? "native" : "classic"; break;
                        case "cpu": c.Cpu = v; break;
                        case "console": c.Console = v; break;
                        case "upscaler": c.Upscaler = v; break;
                        case "scale": c.Scale = v; break;
                        case "sharpening": int.TryParse(v, out c.Sharpening); break;
                        case "frame_generation": c.FrameGen = v; break;
                        case "vram_lock": c.VramLock = v; break;
                        case "skip_intro": c.SkipIntro = v == "1"; break;
                        case "resolution": c.Resolution = v; break;
                        case "owns_dlc": c.OwnsDlc = v == "1"; break;
                        case "launcher_only": c.LauncherOnly = v == "1"; break;
                        case "ask_report": c.AskReport = v != "0"; break;
                        case "vram_warned": c.VramWarned = v; break;
                        case "native_fails": int.TryParse(v, out c.NativeFails); break;
                        case "native_stopped": c.NativeStopped = v == "1"; break;
                        case "native_small_card": c.NativeSmall = v == "1"; break;
                        case "native_ram_seen": c.NativeRam = v == "1"; break;
                        case "cut_apps": c.CutApps = v; break;
                        case "trim_discord": c.TrimDiscord = v == "1"; break;
                        case "power_plan": c.PowerPlan = v == "1"; break;
                        case "bypass_launcher": c.Bypass = v == "1"; break;
                    }
                }
            }
            catch { }
            return c;
        }

        public void Save(string path)
        {
            try
            {
                StringBuilder sb = new StringBuilder();
                sb.AppendLine("; Amertune Launcher");
                sb.AppendLine("mode = " + Mode);
                sb.AppendLine("cpu = " + Cpu);
                sb.AppendLine("console = " + Console);
                sb.AppendLine("upscaler = " + Upscaler);
                sb.AppendLine("scale = " + Scale);
                sb.AppendLine("sharpening = " + Sharpening.ToString(CultureInfo.InvariantCulture));
                sb.AppendLine("frame_generation = " + FrameGen);
                sb.AppendLine("vram_lock = " + VramLock);
                sb.AppendLine("skip_intro = " + (SkipIntro ? "1" : "0"));
                sb.AppendLine("resolution = " + Resolution);
                sb.AppendLine("owns_dlc = " + (OwnsDlc ? "1" : "0"));
                sb.AppendLine("launcher_only = " + (LauncherOnly ? "1" : "0"));
                sb.AppendLine("ask_report = " + (AskReport ? "1" : "0"));
                sb.AppendLine("vram_warned = " + VramWarned);
                sb.AppendLine("native_fails = " + NativeFails.ToString(CultureInfo.InvariantCulture));
                sb.AppendLine("native_stopped = " + (NativeStopped ? "1" : "0"));
                sb.AppendLine("native_small_card = " + (NativeSmall ? "1" : "0"));
                sb.AppendLine("native_ram_seen = " + (NativeRam ? "1" : "0"));
                sb.AppendLine("cut_apps = " + CutApps);
                sb.AppendLine("trim_discord = " + (TrimDiscord ? "1" : "0"));
                sb.AppendLine("power_plan = " + (PowerPlan ? "1" : "0"));
                sb.AppendLine("bypass_launcher = " + (Bypass ? "1" : "0"));
                File.WriteAllText(path, sb.ToString(), new UTF8Encoding(false));
            }
            catch { }
        }
    }

    // ------------------------------------------------------------------------
    // Vérification du PC : ce qui manque pour jouer, et où le trouver
    // (idée reprise d'AURA 1.1.5, verificar-requisitos.cmd, GPL v3)
    // ------------------------------------------------------------------------
    static class Requirements
    {
        public const int Ok = 0, Warn = 1, Bad = 2;

        public sealed class Item
        {
            public int Level;
            public string Text, Url;
            /// À la place d'une page : ce qui corrige le point (null s'il n'y en a pas).
            public Action Fix;
            public Item(int level, string text, string url) { Level = level; Text = text; Url = url; }
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct MEMORYSTATUSEX
        {
            public uint dwLength, dwMemoryLoad;
            public ulong ullTotalPhys, ullAvailPhys, ullTotalPageFile, ullAvailPageFile, ullTotalVirtual, ullAvailVirtual, ullAvailExtendedVirtual;
        }

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool GlobalMemoryStatusEx(ref MEMORYSTATUSEX m);

        private const string VcRedistUrl = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
        private const ulong GiB = 1UL << 30;

        private static string Go(ulong bytes) { return (bytes / (double)GiB).ToString("0.#", CultureInfo.CurrentCulture) + L.T(" Go", " GB"); }

        /// `quick` : sans lancer d'exe (le profil NVIDIA), pour le démarrage du lanceur.
        public static List<Item> Check(string root, bool quick)
        {
            List<Item> items = new List<Item>();
            try { CheckWindows(items); } catch { }
            try { CheckMemory(items); } catch { }
            try { CheckGpu(items); } catch { }
            if (!quick) try { CheckNvProfile(items, root); } catch { }
            if (!quick) try { CheckNativeHeap(items, root); } catch { }
            try { CheckCpu(items); } catch { }
            try { CheckFiles(items, root); } catch { }
            try { CheckDisk(items, root); } catch { }
            return items;
        }

        public static int Worst(List<Item> items)
        {
            int w = Ok;
            foreach (Item i in items) w = Math.Max(w, i.Level);
            return w;
        }

        private static void CheckWindows(List<Item> items)
        {
            if (!Environment.Is64BitOperatingSystem)
            {
                items.Add(new Item(Bad, L.T("Windows 32 bits : le jeu demande Windows 10 ou 11 en 64 bits.", "32-bit Windows: the game needs 64-bit Windows 10 or 11."), null));
                return;
            }
            int build = 0;
            using (RegistryKey k = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\Windows NT\CurrentVersion"))
                if (k != null) int.TryParse((k.GetValue("CurrentBuildNumber") as string) ?? "", NumberStyles.Integer, CultureInfo.InvariantCulture, out build);
            if (build == 0) return;
            string name = build >= 22000 ? "Windows 11" : "Windows 10";
            if (build >= 19045)
                items.Add(new Item(Ok, string.Format(L.T("{0} (build {1})", "{0} (build {1})"), name, build), null));
            else if (build >= 19041)
                items.Add(new Item(Warn, string.Format(L.T("{0} (build {1}) : fais les mises à jour Windows (22H2 au moins).", "{0} (build {1}): run Windows Update (22H2 at least)."), name, build), "ms-settings:windowsupdate"));
            else
                items.Add(new Item(Bad, string.Format(L.T("Windows trop ancien (build {0}) : il faut Windows 10 22H2 ou Windows 11.", "Windows too old (build {0}): Windows 10 22H2 or Windows 11 is needed."), build), "ms-settings:windowsupdate"));
        }

        /// Mémoire vive, arrondie au Go ; 0 si Windows ne la dit pas.
        public static double RamGb()
        {
            MEMORYSTATUSEX m = new MEMORYSTATUSEX { dwLength = (uint)Marshal.SizeOf(typeof(MEMORYSTATUSEX)) };
            return GlobalMemoryStatusEx(ref m) ? Math.Round(m.ullTotalPhys / (double)GiB) : 0;
        }

        /// 16 Go installés en font un peu moins pour Windows.
        internal const ulong Ram16 = 15 * GiB;

        /// La mémoire vive du PC ; 0 : pas connue.
        internal static ulong Ram()
        {
            MEMORYSTATUSEX m = new MEMORYSTATUSEX { dwLength = (uint)Marshal.SizeOf(typeof(MEMORYSTATUSEX)) };
            return GlobalMemoryStatusEx(ref m) ? m.ullTotalPhys : 0;
        }

        private static void CheckMemory(List<Item> items)
        {
            MEMORYSTATUSEX m = new MEMORYSTATUSEX { dwLength = (uint)Marshal.SizeOf(typeof(MEMORYSTATUSEX)) };
            if (!GlobalMemoryStatusEx(ref m) || m.ullTotalPhys == 0) return;
            ulong ram = m.ullTotalPhys;
            if (ram >= Ram16)
                items.Add(new Item(Ok, L.T("Mémoire vive : ", "Memory: ") + Go(ram), null));
            else if (ram >= 7 * GiB)
                items.Add(new Item(Warn, L.T("Mémoire vive : ", "Memory: ") + Go(ram) + L.T(" (16 Go conseillés : ferme les autres programmes avant de jouer).", " (16 GB advised: close other programs before playing)."), null));
            else
                items.Add(new Item(Bad, L.T("Mémoire vive : ", "Memory: ") + Go(ram) + L.T(" (8 Go au moins, 16 Go conseillés).", " (8 GB at least, 16 GB advised)."), null));
            // La limite de mémoire de Windows : mémoire vive + fichier d'échange. La mémoire
            // de la carte y est comptée aussi ; sans fichier d'échange, le jeu peut fermer.
            ulong pageFile = m.ullTotalPageFile > ram ? m.ullTotalPageFile - ram : 0;
            if (pageFile < 4 * GiB)
                items.Add(new Item(Warn, string.Format(L.T("Fichier d'échange de {0} seulement : laisse Windows le gérer (Performances > Avancé > Mémoire virtuelle).", "Page file of only {0}: let Windows manage it (Performance > Advanced > Virtual memory)."), Go(pageFile)), "SystemPropertiesPerformance.exe"));
            else
                items.Add(new Item(Ok, L.T("Fichier d'échange : ", "Page file: ") + Go(pageFile), null));
        }

        private static void CheckGpu(List<Item> items)
        {
            if (Gpu.VramBytes == 0)
            {
                items.Add(new Item(Bad, L.T("Aucune carte graphique DirectX 12 trouvée : installe le pilote de ta carte.", "No DirectX 12 graphics card found: install your card's driver."), null));
                return;
            }
            string line = Gpu.Name + " (" + Go(Gpu.VramBytes) + ")";
            if (Gpu.VramBytes >= 5900UL << 20)
                items.Add(new Item(Ok, line, null));
            else if (Gpu.VramBytes >= 3900UL << 20)
                items.Add(new Item(Warn, line + L.T(" : moins de 6 Go, baisse la résolution ou la qualité.", ": under 6 GB, lower the resolution or quality."), null));
            else
                items.Add(new Item(Bad, line + L.T(" : moins de 4 Go, le jeu risque de ne pas tenir.", ": under 4 GB, the game may not fit."), null));
            DateTime date;
            if (DriverDate(out date) && date < DateTime.Now.AddMonths(-18))
                items.Add(new Item(Warn, string.Format(L.T("Pilote graphique du {0:d} : mets-le à jour.", "Graphics driver from {0:d}: update it."), date),
                    Gpu.IsNvidia ? "https://www.nvidia.com/Download/index.aspx" : Gpu.IsAmd ? "https://www.amd.com/support/download/drivers.html" : "https://www.intel.com/content/www/us/en/download-center/home.html"));
        }

        /// La date du pilote de la carte retenue.
        private static bool DriverDate(out DateTime date)
        {
            return DateTime.TryParseExact(DriverValue("DriverDate"), new[] { "M-d-yyyy", "MM-dd-yyyy" }, CultureInfo.InvariantCulture, DateTimeStyles.None, out date);
        }

        /// Ce que le registre des cartes d'affichage dit du pilote de la carte retenue ; vide s'il ne dit rien.
        public static string DriverValue(string name)
        {
            try
            {
                using (RegistryKey cls = Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}"))
                {
                    if (cls == null) return "";
                    foreach (string sub in cls.GetSubKeyNames())
                    {
                        if (sub.Length != 4) continue;
                        try
                        {
                            using (RegistryKey k = cls.OpenSubKey(sub))
                            {
                                if (k == null) continue;
                                string desc = ((k.GetValue("DriverDesc") as string) ?? "").Trim();
                                if (desc.Length == 0 || !string.Equals(desc, Gpu.Name, StringComparison.OrdinalIgnoreCase)) continue;
                                string text = (k.GetValue(name) as string) ?? "";
                                if (text.Length > 0) return text;
                            }
                        }
                        catch { }
                    }
                }
            }
            catch { }
            return "";
        }

        /// Les exe du jeu (bin\larp*.exe) et le tas de shaders que le pilote NVIDIA donne à
        /// chacun : 512 Mo par défaut, trop peu pour le jeu (1 ou 2 Go avec `nv-profile`).
        private static void CheckNvProfile(List<Item> items, string root)
        {
            if (!Gpu.IsNvidia) return;
            string bin = Path.Combine(root, "bin");
            if (!Directory.Exists(bin)) return;
            List<string> exes = new List<string>();
            foreach (string f in Directory.GetFiles(bin, "larp*.exe")) exes.Add(Path.GetFileName(f));
            if (exes.Count == 0) return;
            StringBuilder args = new StringBuilder("nv-profile");
            foreach (string e in exes) args.Append(" --exe ").Append(e);
            string output = RunHidden(Path.Combine(bin, exes[0]), args.ToString(), 15000);
            if (output == null) return;
            List<string> low = new List<string>();
            foreach (string e in exes)
            {
                Match m = Regex.Match(output, "^" + Regex.Escape(e) + @":.*?shader heap (\d+) MiB", RegexOptions.Multiline | RegexOptions.IgnoreCase);
                int mb;
                if (!m.Success || !int.TryParse(m.Groups[1].Value, NumberStyles.Integer, CultureInfo.InvariantCulture, out mb) || mb < 1024) low.Add(e);
            }
            if (low.Count == 0)
            {
                items.Add(new Item(Ok, string.Format(L.T("Profil NVIDIA (tas de shaders) : en place pour les {0} exe", "NVIDIA profile (shader heap): set for all {0} exes"), exes.Count), null));
                return;
            }
            int size = Native.HeapWanted();
            Item item = new Item(Warn, string.Format(L.T("Profil NVIDIA : tas de shaders à 512 Mo (défaut du pilote) pour {0}. Correction : {1} Mo pour tous les exe (demande les droits administrateur).", "NVIDIA profile: shader heap at 512 MB (driver default) for {0}. Fix: {1} MB for every exe (asks for administrator rights)."), string.Join(", ", low.ToArray()), size), null);
            string exe = Path.Combine(bin, exes[0]);
            string install = "nv-profile --mb " + size.ToString(CultureInfo.InvariantCulture) + args.ToString().Substring("nv-profile".Length);
            item.Fix = () =>
            {
                ProcessStartInfo psi = new ProcessStartInfo(exe, install) { UseShellExecute = true, Verb = "runas", WorkingDirectory = bin, WindowStyle = ProcessWindowStyle.Hidden };
                using (Process p = Process.Start(psi)) { if (p != null) p.WaitForExit(30000); }
            };
            items.Add(item);
        }

        /// La même place pour le jeu natif, qui a son propre profil dans le pilote.
        private static void CheckNativeHeap(List<Item> items, string root)
        {
            if (!Native.Present(root) || Native.Card() != null || !File.Exists(Native.GameProgram(root))) return;
            NativeStatus s = Native.Status(root, LauncherForm.LoadGameDir(root));
            if (s.HeapMb == 0) return;
            if (!Native.HeapLow(s))
            {
                items.Add(new Item(Ok, string.Format(L.T("Profil NVIDIA du mode natif (tas de shaders) : {0} Mo", "NVIDIA profile for native mode (shader heap): {0} MB"), s.HeapMb), null));
                return;
            }
            Item item = new Item(Warn, string.Format(L.T("Profil NVIDIA du mode natif : tas de shaders à {0} Mo. Trop peu, le jeu peut s'arrêter en pleine partie. Correction : {1} Mo (demande les droits administrateur).", "NVIDIA profile for native mode: shader heap at {0} MB. Too little, the game may stop while playing. Fix: {1} MB (asks for administrator rights)."), s.HeapMb, Native.HeapWanted()), null);
            item.Fix = () => Native.FixHeap(root);
            items.Add(item);
        }

        /// La sortie d'un exe lancé sans fenêtre, ou null s'il ne répond pas à temps.
        private static string RunHidden(string exe, string args, int timeoutMs)
        {
            ProcessStartInfo psi = new ProcessStartInfo(exe, args)
            {
                UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true,
                WorkingDirectory = Path.GetDirectoryName(exe)
            };
            using (Process p = Process.Start(psi))
            {
                if (p == null) return null;
                p.StandardError.ReadToEndAsync();
                System.Threading.Tasks.Task<string> output = p.StandardOutput.ReadToEndAsync();
                if (!p.WaitForExit(timeoutMs)) { try { p.Kill(); } catch { } return null; }
                return output.Result;
            }
        }

        private static void CheckCpu(List<Item> items)
        {
            if (Cpu.Avx2)
                items.Add(new Item(Ok, Cpu.Name, null));
            else
                items.Add(new Item(Warn, Cpu.Name + L.T(" : sans AVX2, seule la version générique (plus lente) tourne.", ": without AVX2, only the generic (slower) build runs."), null));
        }

        private static void CheckFiles(List<Item> items, string root)
        {
            string bin = Path.Combine(root, "bin");
            string sys = Environment.SystemDirectory;
            List<string> missingVc = new List<string>();
            foreach (string f in new[] { "vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll" })
                if (!File.Exists(Path.Combine(bin, f)) && !File.Exists(Path.Combine(sys, f))) missingVc.Add(f);
            if (missingVc.Count > 0)
                items.Add(new Item(Bad, L.T("Visual C++ 2015-2022 (x64) manque (", "Visual C++ 2015-2022 (x64) is missing (") + string.Join(", ", missingVc.ToArray()) + L.T(") : installe-le depuis Microsoft.", "): install it from Microsoft."), VcRedistUrl));
            else
                items.Add(new Item(Ok, L.T("Visual C++ 2015-2022 : présent", "Visual C++ 2015-2022: present"), null));
            List<string> missing = new List<string>();
            foreach (string f in new[] { "SDL3.dll", @"D3D12\D3D12Core.dll" })
                if (!File.Exists(Path.Combine(bin, f))) missing.Add(@"bin\" + f);
            if (missing.Count > 0)
                items.Add(new Item(Bad, L.T("Fichiers d'amertune manquants : ", "Missing amertune files: ") + string.Join(", ", missing.ToArray()) + L.T(". Réinstalle l'archive en entier (ton antivirus a pu les retirer).", ". Reinstall the whole archive (your antivirus may have removed them)."), "https://github.com/41437y/amertune/releases/latest"));
        }

        private static void CheckDisk(List<Item> items, string root)
        {
            if (Disk.IsHard(root)) items.Add(new Item(Warn, Disk.Advice(root), null));
            DriveInfo d = new DriveInfo(Path.GetPathRoot(Path.GetFullPath(root)));
            if (!d.IsReady) return;
            ulong free = (ulong)d.AvailableFreeSpace;
            if (free < 5 * GiB)
                items.Add(new Item(Warn, string.Format(L.T("Plus que {0} libres sur {1} : le cache des shaders et les sauvegardes ont besoin de place.", "Only {0} free on {1}: the shader cache and saves need room."), Go(free), d.Name), null));
            else
                items.Add(new Item(Ok, string.Format(L.T("Espace libre sur {0} : {1}", "Free space on {0}: {1}"), d.Name, Go(free)), null));
        }
    }

    /// Le disque où amertune est installé : un disque dur ralentit la compilation des
    /// shaders et les chargements au point de paraître bloqué.
    static class Disk
    {
        [StructLayout(LayoutKind.Sequential)]
        private struct Query { public int Property, Type; public byte More; }

        [StructLayout(LayoutKind.Sequential)]
        private struct SeekPenalty { public uint Version, Size; [MarshalAs(UnmanagedType.U1)] public bool Incurs; }

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern Microsoft.Win32.SafeHandles.SafeFileHandle CreateFile(string name, uint access, uint share, IntPtr security, uint creation, uint flags, IntPtr template);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool DeviceIoControl(Microsoft.Win32.SafeHandles.SafeFileHandle device, uint code, ref Query query, int querySize, out SeekPenalty answer, int answerSize, out int returned, IntPtr overlapped);

        private static bool? _hard;

        /// Vrai seulement si Windows dit que c'est un disque dur ; faux aussi quand il ne sait pas.
        public static bool IsHard(string path)
        {
            if (_hard == null) _hard = Ask(path) == true;
            return _hard.Value;
        }

        /// Ce que Windows dit du disque, sans droits d'administrateur ; null s'il ne répond pas
        /// (certains disques USB, un dossier du réseau).
        public static bool? Ask(string path)
        {
            try
            {
                string letter = Path.GetPathRoot(Path.GetFullPath(path)).TrimEnd('\\');
                if (letter.Length != 2 || letter[1] != ':') return null;
                using (var volume = CreateFile(@"\\.\" + letter, 0, 3, IntPtr.Zero, 3, 0, IntPtr.Zero))
                {
                    if (volume.IsInvalid) return null;
                    Query q = new Query { Property = 7 };   // StorageDeviceSeekPenaltyProperty
                    SeekPenalty answer;
                    int got;
                    if (!DeviceIoControl(volume, 0x2D1400, ref q, Marshal.SizeOf(typeof(Query)), out answer, Marshal.SizeOf(typeof(SeekPenalty)), out got, IntPtr.Zero) || got < 9) return null;
                    return answer.Incurs;
                }
            }
            catch { return null; }
        }

        public static string Advice(string path)
        {
            return string.Format(L.T("{0} est un disque dur. Veuillez déplacer le dossier d'amertune sur un disque SSD.", "{0} is a hard disk. Please move the amertune folder to an SSD."), Path.GetPathRoot(Path.GetFullPath(path)));
        }
    }

    // ------------------------------------------------------------------------
    // Fenêtre principale
    // ------------------------------------------------------------------------
    sealed class LauncherForm : NeonForm
    {
        // Application Discord Amertune (portail développeur de Discord) : vide = pas de statut.
        private static readonly string DiscordAppId = "1584971771889717454";
        private readonly string _root;
        private readonly string _cfgPath;
        private Config _cfg;
        private bool _loading = true;

        private TextBox _txtGame;
        private Button _btnUpdate;
        private Updater.Release _latest;
        private Label _lblGameState, _lblCpu, _lblExe, _lblGpu, _lblSharp, _lblStatus;
        private ComboBox _cbCpu, _cbUpscaler, _cbScale, _cbFrameGen;
        private RadioButton _rbSeriesS, _rbSeriesX;
        private NeonSlider _tbSharp;
        private CheckBox _chk6, _chk8, _chkIntro, _chkDlc;
        private ComboBox _cbRes;
        private static readonly string[] Resolutions = { "native", "3840x2160", "2560x1440", "1920x1080", "1600x900", "1366x768", "1280x720" };
        private Button _btnPlay, _btnShortcut;
        private CheckBox _chkLauncherOnly;
        private bool _ready;
        private NeonBar _progress;
        private Grid _page;

        // Compilation des shaders (LARP_PRELOAD) : le jeu tourne caché, sans qu'on y joue.
        private Button _btnShaders;
        private Label _lblShaders;
        private Process _preload;
        private System.Windows.Forms.Timer _hideTimer;
        private StreamWriter _preloadLog;
        private readonly object _preloadLock = new object();
        private long _preloadTotal;
        private bool _playAfterPreload, _benchAfterPreload, _preloadStopped;
        // Le jeu a écrit « preload done » : la compilation est allée au bout, même si sa
        // fermeture renvoie ensuite un autre code (Streamline peut la faire finir en -1).
        private volatile bool _preloadDone;

        // Benchmark : le jeu rejoue la séquence tout seul et se ferme après chaque passage.
        private Button _btnBench;
        private Benchmark _bench;

        private static readonly string[] Scales = { "1.00", "0.77", "0.667", "0.58", "0.50", "0.333" };

        public LauncherForm()
        {
            _root = FindRoot();
            _cfgPath = Path.Combine(_root, "amertune-launcher.ini");
            Cpu.Detect();
            Gpu.Detect();
            _cfg = Config.Load(_cfgPath);
            _cfg.Fill();
            Native.Family = Family(_cfg);
            Native.TrySmall = _cfg.NativeSmall;
            _hasNative = Native.Present(_root);

            PlaceShaders();
            BuildUi();
            LoadIntoUi();
            _loading = false;
            RefreshState();
            Updater.CleanupOld();
            MusicFolder.Ensure(_root);
            ShortcutUpgrade.Apply(_root);
            PlayLogs.Tidy(_root);
            // La liste fournie est ajoutée dès l'ouverture : elle sert aussi à qui joue ensuite par son raccourci.
            // Le jeu prépare ce qu'elle ajoute à son démarrage suivant, au menu, avec sa barre.
            Shown += (s, e) => ThreadPool.QueueUserWorkItem(o => AddKnownPipelines());
            Shown += (s, e) => { SayShaderProblem(); ResetAmdCacheOnce(); ShowRequirements(true); CheckForUpdate(); };
            if (_hasNative) Shown += (s, e) => LookAtNative();
            FormClosing += (s, e) => { _playAfterPreload = _benchAfterPreload = false; StopPreload(); if (_bench != null) _bench.Stop(); if (_setup != null) _setup.StopAndWait(3000); };
        }

        // Pourquoi les shaders de la carte n'ont pas pu être mis en place (null : ils le sont).
        private string _shaderProblem;

        private void PlaceShaders()
        {
            _shaderProblem = null;
            try
            {
                if (ShaderVariants.Apply(_root, Gpu.GameVendorId, Benchmark.GameRunning) > 0) _coverageKey = null;
            }
            catch (Exception ex) { _shaderProblem = ex.Message; }
        }

        private void SayShaderProblem()
        {
            if (_shaderProblem == null) return;
            NeonMessage.Show(this, L.T("Les shaders prévus pour cette carte graphique n'ont pas pu être mis en place :\n", "The shaders meant for this graphics card could not be put in place:\n") + _shaderProblem,
                "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Warning);
        }

        /// Ce que le PC a et ce qui lui manque pour jouer. `onlyIfBlocking` : au démarrage,
        /// la fenêtre ne s'ouvre que s'il manque de quoi lancer le jeu.
        private void ShowRequirements(bool onlyIfBlocking)
        {
            List<Requirements.Item> items = Requirements.Check(_root, onlyIfBlocking);
            int worst = Requirements.Worst(items);
            if (onlyIfBlocking && worst < Requirements.Bad) return;
            StringBuilder sb = new StringBuilder();
            Requirements.Item fix = null;
            foreach (Requirements.Item i in items)
            {
                sb.Append(i.Level == Requirements.Ok ? "✔  " : i.Level == Requirements.Warn ? "⚠  " : "✖  ").AppendLine(i.Text);
                if (fix == null && (i.Url != null || i.Fix != null) && i.Level == worst) fix = i;
            }
            sb.AppendLine();
            sb.Append(worst == Requirements.Ok ? L.T("Tout est en ordre.", "Everything is in order.")
                : worst == Requirements.Warn ? L.T("Le jeu peut tourner, mais ces points peuvent gêner.", "The game can run, but these points may get in the way.")
                : L.T("Il manque de quoi lancer le jeu.", "Something the game needs is missing."));
            MessageBoxIcon icon = worst == Requirements.Ok ? MessageBoxIcon.Information : worst == Requirements.Warn ? MessageBoxIcon.Warning : MessageBoxIcon.Error;
            if (fix == null)
            {
                NeonMessage.Show(this, sb.ToString(), L.T("Amertune - vérification du PC", "Amertune - PC check"), MessageBoxButtons.OK, icon);
                return;
            }
            sb.AppendLine().AppendLine().Append(fix.Fix != null ? L.T("Le corriger maintenant ?", "Fix it now?") : L.T("Ouvrir de quoi le corriger ?", "Open what fixes it?"));
            if (NeonMessage.Show(this, sb.ToString(), L.T("Amertune - vérification du PC", "Amertune - PC check"), MessageBoxButtons.YesNo, icon) != DialogResult.Yes) return;
            try
            {
                if (fix.Fix != null) { fix.Fix(); ShowRequirements(false); }
                else Process.Start(new ProcessStartInfo(fix.Url) { UseShellExecute = true });
            }
            catch (System.ComponentModel.Win32Exception ex)
            {
                // 1223 : la demande de droits administrateur a été refusée.
                if (ex.NativeErrorCode != 1223) NeonMessage.Show(this, L.T("Ouverture impossible :\n", "Could not open it:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
            catch (Exception ex) { NeonMessage.Show(this, L.T("Ouverture impossible :\n", "Could not open it:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error); }
        }

        /// Le dossier d'AMER : celui du lanceur, ou son parent s'il est rangé dans un sous-dossier.
        internal static string FindRoot()
        {
            string dir = AppDomain.CurrentDomain.BaseDirectory.TrimEnd(new[] { '\\' });
            if (Directory.Exists(Path.Combine(dir, "bin"))) return dir;
            DirectoryInfo parent = Directory.GetParent(dir);
            if (parent != null && Directory.Exists(Path.Combine(parent.FullName, "bin"))) return parent.FullName;
            return dir;
        }

        // ---------------- Interface ----------------

        private const int Column = 465, Inside = Column - 28;

        private void BuildUi()
        {
            Text = "Amertune";
            FormBorderStyle = FormBorderStyle.FixedSingle;
            StartPosition = FormStartPosition.CenterScreen;
            Scene = true;
            try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { }

            _page = new Grid(1) { AutoSize = false, Dock = DockStyle.Fill, Padding = Theme.Pad(26, 10, 26, 22) };
            _page.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            _page.RowCount = 4;
            _page.RowStyles.Add(new RowStyle(SizeType.AutoSize));
            _page.RowStyles.Add(new RowStyle(SizeType.AutoSize));
            _page.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
            _page.RowStyles.Add(new RowStyle(SizeType.AutoSize));
            Controls.Add(_page);

            // En-tête
            Grid head = new Grid(4) { Anchor = AnchorStyles.Left | AnchorStyles.Right, Margin = Theme.Pad(-12, 0, 0, 8) };
            head.Wide(0);
            head.Controls.Add(new Banner(L.T("par 41437 et Claude", "by 41437 and Claude")), 0, 0);
            Button report = new NeonButton(L.T("SIGNALER UN PROBLÈME", "REPORT A PROBLEM"), Look.Outline) { Anchor = AnchorStyles.None, Margin = Theme.Pad(0, 3, 8, 3) };
            report.Click += (s, e) => ReportProblem();
            Button check = new NeonButton(L.T("VÉRIFIER MON PC", "CHECK MY PC"), Look.Outline) { Anchor = AnchorStyles.None };
            check.Click += (s, e) => ShowRequirements(false);
            _btnBench = new NeonButton(BenchText, Look.Outline) { Anchor = AnchorStyles.None, Margin = Theme.Pad(8, 3, 0, 3) };
            _btnBench.Click += (s, e) => { if (_bench != null) _bench.Stop(); else StartBenchmark(); };
            head.Controls.Add(report, 1, 0);
            head.Controls.Add(check, 2, 0);
            if (Benchmark.Available(_root)) head.Controls.Add(_btnBench, 3, 0);
            _page.Controls.Add(head, 0, 0);
            _btnUpdate = new NeonButton("", Look.Sun) { Visible = false, Anchor = AnchorStyles.Left | AnchorStyles.Right, Margin = Theme.Pad(0, 0, 0, 12) };
            _btnUpdate.Click += (s, e) => RunUpdate();
            _page.Controls.Add(_btnUpdate, 0, 1);

            Grid columns = new Grid(2) { Dock = DockStyle.Fill };
            Grid left = new Grid(1) { MinimumSize = new Size(Theme.S(Column), 0), Margin = Theme.Pad(0, 0, 18, 0) };
            Grid right = new Grid(1) { MinimumSize = new Size(Theme.S(Column), 0) };
            columns.Controls.Add(left, 0, 0);
            columns.Controls.Add(right, 1, 0);
            _page.Controls.Add(columns, 0, 2);

            if (_hasNative) left.Controls.Add(ModeCard());

            // Jeu
            Card tGame = new Card(L.T("Jeu", "Game"), 2);
            tGame.Wide(0);
            _txtGame = new TextBox { ReadOnly = true, BorderStyle = BorderStyle.None, BackColor = Theme.Rgb(0x1F0D33), ForeColor = Theme.Dim, Font = Theme.Body(13.5), Anchor = AnchorStyles.Left | AnchorStyles.Right, Margin = Theme.Pad(0, 3, 10, 3) };
            Button btnBrowse = new NeonButton(L.T("Parcourir…", "Browse…"), Look.Small) { Margin = Theme.Pad(0, 0, 0, 0) };
            btnBrowse.Click += (s, e) => BrowseGame();
            _lblGameState = Theme.Text("");
            _lblGameState.MaximumSize = new Size(Theme.S(Inside), 0);
            tGame.Controls.Add(_txtGame, 0, 1);
            tGame.Controls.Add(btnBrowse, 1, 1);
            tGame.Add(_lblGameState, 0, 2, 2);
            left.Controls.Add(tGame);

            // Processeur
            Card tCpu = new Card(L.T("Processeur", "Processor"), 2);
            tCpu.Wide(1);
            _lblCpu = Theme.Text("");
            _cbCpu = new NeonCombo(300) { Anchor = AnchorStyles.Right };
            _cbCpu.Items.Add(L.T("Automatique", "Automatic"));
            foreach (CpuFamily f in Cpu.Families) _cbCpu.Items.Add(f);
            _cbCpu.SelectedIndexChanged += (s, e) => Changed();
            _lblExe = Theme.Small("", Inside);
            tCpu.Add(_lblCpu, 0, 1, 2);
            tCpu.Controls.Add(Caption(L.T("Version de l'exe", "Exe version")), 0, 2);
            tCpu.Controls.Add(_cbCpu, 1, 2);
            tCpu.Add(_lblExe, 0, 3, 2);
            left.Controls.Add(tCpu);

            // Mémoire vidéo et shaders
            Card tVram = new Card(L.T("Mémoire vidéo et shaders", "Video memory and shaders"), 2);
            tVram.Wide(0);
            _lblGpu = Theme.Text("");
            _chk6 = new NeonCheck(L.T("Verrou 6 Go : Tier A, interface en demi-résolution", "6 GB lock: Tier A, half-resolution UI"));
            _chk8 = new NeonCheck(L.T("Verrou 8 Go : budget de 6400 Mo, pas de textures gardées", "8 GB lock: 6400 MB budget, no kept textures"));
            _chk6.CheckedChanged += (s, e) => { if (_chk6.Checked) _chk8.Checked = false; Changed(); };
            _chk8.CheckedChanged += (s, e) => { if (_chk8.Checked) _chk6.Checked = false; Changed(); };
            _lblShaders = Theme.Text("");
            _lblShaders.MaximumSize = new Size(Theme.S(Inside - 175), 0);
            _lblShaders.Anchor = AnchorStyles.Left;
            _btnShaders = new NeonButton(L.T("Compiler les shaders", "Compile shaders"), Look.Small) { Anchor = AnchorStyles.Right, Margin = Theme.Pad(0, 6, 0, 0) };
            _btnShaders.Click += (s, e) => { if (_preload != null) { _playAfterPreload = false; _preloadStopped = true; StopPreload(); } else CompileShaders(false); };
            tVram.Add(_lblGpu, 0, 1, 2);
            tVram.Add(_chk6, 0, 2, 2);
            tVram.Add(_chk8, 0, 3, 2);
            tVram.Controls.Add(_lblShaders, 0, 4);
            tVram.Controls.Add(_btnShaders, 1, 4);
            // Image
            Card tPic = new Card(L.T("Réglages rapides", "Quick settings"), 2);
            tPic.Wide(0);
            Row consoleRow = new Row { Anchor = AnchorStyles.Left };
            _rbSeriesS = new NeonRadio("Series S");
            _rbSeriesX = new NeonRadio("Series X");
            _rbSeriesS.CheckedChanged += (s, e) => Changed();
            consoleRow.Controls.Add(_rbSeriesS);
            consoleRow.Controls.Add(_rbSeriesX);
            Row(tPic, L.T("Version", "Version"), consoleRow);

            _cbRes = Combo(Resolutions.Select(r => r == "native" ? NativeText() : r).ToArray());
            Row(tPic, L.T("Résolution", "Resolution"), _cbRes);

            _cbUpscaler = Combo(new[] { "DLSS", "FSR", L.T("Aucun", "None") });
            Row(tPic, L.T("Mise à l'échelle", "Upscaler"), _cbUpscaler);

            _cbScale = Combo(new[]
            {
                L.T("Natif (1.00)", "Native (1.00)"),
                L.T("Ultra qualité (0.77)", "Ultra quality (0.77)"),
                L.T("Qualité (0.667)", "Quality (0.667)"),
                L.T("Équilibré (0.58)", "Balanced (0.58)"),
                L.T("Performance (0.50)", "Performance (0.50)"),
                L.T("Ultra performance (0.333)", "Ultra performance (0.333)")
            });
            Row(tPic, L.T("Qualité", "Quality"), _cbScale);

            Row sharpRow = new Row { Anchor = AnchorStyles.Left };
            _tbSharp = new NeonSlider(160) { AccessibleName = L.T("Netteté", "Sharpening") };
            _lblSharp = Theme.Text("");
            _lblSharp.Margin = Theme.Pad(6, 5, 0, 0);
            _tbSharp.ValueChanged += (s, e) => { _lblSharp.Text = SharpText(); Changed(); };
            sharpRow.Controls.Add(_tbSharp);
            sharpRow.Controls.Add(_lblSharp);
            Row(tPic, L.T("Netteté", "Sharpening"), sharpRow);

            _cbFrameGen = Combo(new[] { L.T("Désactivée", "Off"), "x2", "x3", "x4" });
            Row(tPic, L.T("Génération d'images", "Frame generation"), _cbFrameGen);
            _chkIntro = new NeonCheck(L.T("Passer l'intro", "Skip the intro")) { Margin = Theme.Pad(0, 10, 0, 2) };
            _chkIntro.CheckedChanged += (s, e) => Changed();
            _chkDlc = new NeonCheck(L.T("Je possède toutes les extensions (DLC) du jeu", "I own all the game's add-ons (DLC)"));
            _chkDlc.CheckedChanged += (s, e) => Changed();
            tPic.Add(_chkIntro, 0, 7, 2);
            tPic.Add(_chkDlc, 0, 8, 2);
            right.Controls.Add(tPic);
            (_hasNative ? right : left).Controls.Add(tVram);

            // Bas
            Grid foot = new Grid(2) { Anchor = AnchorStyles.Left | AnchorStyles.Right };
            foot.Wide(1);
            Grid state = new Grid(1) { MinimumSize = new Size(Theme.S(300), 0), Anchor = AnchorStyles.Left, Margin = Theme.Pad(0, 0, 18, 0) };
            _progress = new NeonBar(300) { Visible = false, Margin = Theme.Pad(0, 2, 0, 6) };
            _lblStatus = Theme.Small("", 300);
            // Le raccourci est la façon normale de jouer ; Jouer n'apparaît que si on le coche.
            _btnShortcut = new NeonButton(L.T("CRÉER UN RACCOURCI DE LANCEMENT", "CREATE A LAUNCH SHORTCUT"), Look.BigSun) { Anchor = AnchorStyles.Left | AnchorStyles.Right, Margin = Padding.Empty };
            _btnShortcut.Click += (s, e) => OpenShortcutMaker();
            _chkLauncherOnly = new NeonCheck(L.T("Je passe par le lanceur à chaque fois", "I go through the launcher every time"));
            _chkLauncherOnly.CheckedChanged += (s, e) => Changed();
            _btnPlay = new NeonButton(L.T("Jouer", "Play"), Look.Outline) { Visible = false, Margin = Theme.Pad(0, 4, 0, 0), MinimumSize = new Size(Theme.S(110), 0) };
            _btnPlay.Click += (s, e) => Play();
            state.Controls.Add(_lblStatus);
            state.Controls.Add(_progress);
            state.Controls.Add(_chkLauncherOnly);
            state.Controls.Add(_btnPlay);
            foot.Controls.Add(state, 0, 0);
            foot.Controls.Add(_btnShortcut, 1, 0);
            _page.Controls.Add(foot, 0, 3);
            AcceptButton = _btnShortcut;

            ClientSize = new Size(Theme.S(1000), Theme.S(680));
            EventHandler fit = (s, e) => Fit();
            foreach (Control c in new Control[] { head, _btnUpdate, left, right, foot }) c.SizeChanged += fit;
            _btnUpdate.VisibleChanged += fit;
            Resize += fit; // Rouverte : ce qui a changé pendant qu'elle était réduite.
        }

        /// La fenêtre grandit quand un message plus long que d'habitude ne tient plus.
        /// Réduite, elle n'a plus de taille : la mesurer alors la faisait revenir large de quelques lettres.
        private void Fit()
        {
            if (WindowState == FormWindowState.Minimized || ClientSize.Width < 1) return;
            int width = Theme.S(1000);
            int height = Math.Max(Theme.S(680), _page.GetPreferredSize(new Size(width, 0)).Height);
            if (ClientSize == new Size(width, height)) return;
            ClientSize = new Size(width, height);
            Rectangle room = Screen.FromControl(this).WorkingArea;
            if (Visible && Bottom > room.Bottom && Top > room.Top) Top = Math.Max(room.Top, room.Bottom - Height);
        }

        private static Label Caption(string text)
        {
            Label l = Theme.Text(text);
            l.Anchor = AnchorStyles.Left;
            l.Margin = Theme.Pad(0, 6, 12, 6);
            return l;
        }

        private static string NativeText()
        {
            Rectangle b = Screen.PrimaryScreen.Bounds;
            return string.Format(CultureInfo.InvariantCulture, L.T("Native de l'écran ({0}x{1})", "Screen native ({0}x{1})"), b.Width, b.Height);
        }

        private ComboBox Combo(string[] items)
        {
            ComboBox cb = new NeonCombo(232);
            cb.Items.AddRange(items);
            cb.SelectedIndexChanged += (s, e) => Changed();
            return cb;
        }

        private static void Row(Grid t, string label, Control c)
        {
            int r = t.RowCount = Math.Max(1, t.RowCount) + 1;
            t.Controls.Add(Caption(label), 0, r - 1);
            t.Controls.Add(c, 1, r - 1);
        }

        private string SharpText()
        {
            return _tbSharp.Value == 0 ? L.T("désactivée", "off") : (_tbSharp.Value / 10.0).ToString("0.0", CultureInfo.InvariantCulture);
        }

        private void LoadIntoUi()
        {
            _txtGame.Text = LoadGameDir(_root);

            CpuFamily f = Cpu.Find(_cfg.Cpu);
            _cbCpu.SelectedIndex = f == null ? 0 : Array.IndexOf(Cpu.Families, f) + 1;

            _rbSeriesX.Checked = _cfg.Console == "series-x";
            _rbSeriesS.Checked = !_rbSeriesX.Checked;

            _cbUpscaler.SelectedIndex = _cfg.Upscaler == "dlss" ? 0 : (_cfg.Upscaler == "fsr" ? 1 : 2);
            int si = Array.IndexOf(Scales, _cfg.Scale);
            _cbScale.SelectedIndex = si < 0 ? 2 : si;
            _tbSharp.Value = Math.Max(0, Math.Min(10, _cfg.Sharpening));
            _lblSharp.Text = SharpText();
            _cbFrameGen.SelectedIndex = _cfg.FrameGen == "2x" ? 1 : (_cfg.FrameGen == "3x" ? 2 : (_cfg.FrameGen == "4x" ? 3 : 0));

            _chk6.Checked = _cfg.VramLock == "6";
            _chk8.Checked = _cfg.VramLock == "8";
            _chkIntro.Checked = _cfg.SkipIntro;
            _chkDlc.Checked = _cfg.OwnsDlc;
            _chkLauncherOnly.Checked = _cfg.LauncherOnly;
            int ri = Array.IndexOf(Resolutions, _cfg.Resolution);
            _cbRes.SelectedIndex = ri < 0 ? 0 : ri;

            _lblCpu.Text = Cpu.Name;
            _lblGpu.Text = string.Format(CultureInfo.InvariantCulture, "{0} ({1:0.#} {2})", Gpu.Name, Gpu.VramGb, L.T("Go", "GB"));
        }

        private void Changed()
        {
            if (_loading) return;
            int ci = _cbCpu.SelectedIndex;
            _cfg.Cpu = ci <= 0 ? "auto" : Cpu.Families[ci - 1].Id;
            _cfg.Console = _rbSeriesX.Checked ? "series-x" : "series-s";
            _cfg.Upscaler = _cbUpscaler.SelectedIndex == 0 ? "dlss" : (_cbUpscaler.SelectedIndex == 1 ? "fsr" : "off");
            _cfg.Scale = Scales[Math.Max(0, _cbScale.SelectedIndex)];
            _cfg.Sharpening = _tbSharp.Value;
            _cfg.FrameGen = new[] { "off", "2x", "3x", "4x" }[Math.Max(0, _cbFrameGen.SelectedIndex)];
            _cfg.VramLock = _chk6.Checked ? "6" : (_chk8.Checked ? "8" : "off");
            _cfg.SkipIntro = _chkIntro.Checked;
            _cfg.OwnsDlc = _chkDlc.Checked;
            _cfg.LauncherOnly = _chkLauncherOnly.Checked;
            _cfg.Resolution = Resolutions[Math.Max(0, _cbRes.SelectedIndex)];
            _cfg.Save(_cfgPath);
            RefreshState();
            // Un autre exe natif : sa préparation est à revoir.
            if (_hasNative && Native.Family != ChosenFamily()) { Native.Family = ChosenFamily(); LookAtNative(); }
        }

        private string ChosenFamily() { return Family(_cfg); }

        internal static string Family(Config cfg)
        {
            return cfg.Cpu == "auto" || Cpu.Find(cfg.Cpu) == null ? Cpu.Recommended() : cfg.Cpu;
        }

        /// L'exe de la famille, sinon bin\larp.exe.
        private string ExeFor(string fam, out bool fallback)
        {
            string exe = Path.Combine(_root, @"bin\larp-" + fam + ".exe");
            fallback = !File.Exists(exe);
            return fallback ? Path.Combine(_root, @"bin\larp.exe") : exe;
        }

        private void RefreshState()
        {
            string game = _txtGame.Text;
            bool ok = game.Length > 0 && File.Exists(Path.Combine(game, "game_scarlett_master.exe"));
            _lblGameState.Text = game.Length == 0
                ? L.T("Choisis le dossier qui contient game_scarlett_master.exe.", "Pick the folder that holds game_scarlett_master.exe.")
                : (ok ? L.T("✔ Jeu trouvé.", "✔ Game found.") : L.T("✘ game_scarlett_master.exe introuvable dans ce dossier.", "✘ game_scarlett_master.exe is not in this folder."));
            _lblGameState.ForeColor = ok ? Theme.Good : Theme.Bad;

            string fam = ChosenFamily();
            CpuFamily f = Cpu.Find(fam);
            bool fallback;
            string exe = ExeFor(fam, out fallback);
            string head = _cfg.Cpu == "auto" ? L.T("Détecté : ", "Detected: ") + f.Label + "\n" : "";
            if (!File.Exists(exe))
                _lblExe.Text = head + L.T("✘ Aucun exe trouvé dans bin.", "✘ No executable found in bin.");
            else if (fallback)
                _lblExe.Text = head + string.Format(L.T("larp-{0}.exe absent : bin\\larp.exe sera utilisé.", "larp-{0}.exe missing: bin\\larp.exe will be used."), fam);
            else
                _lblExe.Text = head + "bin\\" + Path.GetFileName(exe);
            if (_hasNative && _cfg.Mode == "native") _lblExe.Text += L.T(" (natif : ", " (native: ") + Path.GetFileName(Native.Program(_root)) + ")";
            if (!Cpu.Supports(fam))
                _lblExe.Text += L.T("\n⚠ Ce processeur ne semble pas compatible avec cette famille.", "\n⚠ This processor does not look compatible with this family.");
            _lblExe.ForeColor = !File.Exists(exe) || !Cpu.Supports(fam) ? Theme.Bad : Theme.Dim;

            _cbScale.Enabled = _cfg.Upscaler != "off";
            _tbSharp.Enabled = _cfg.Upscaler != "off";
            bool running = _preload != null || _bench != null || _setup != null;
            _ready = ok && File.Exists(exe);
            _btnPlay.Enabled = _ready && _preload == null && _bench == null && !_playing;
            _btnPlay.Visible = _cfg.LauncherOnly;
            AcceptButton = _cfg.LauncherOnly ? _btnPlay : _btnShortcut;
            if (_bench == null) _btnBench.Enabled = _ready && !running;
            if (_setup != null) _btnShaders.Enabled = false;
            if (!running)
            {
                _btnShaders.Enabled = ok && File.Exists(exe);
                _btnShaders.Text = L.T("Compiler les shaders", "Compile shaders");
                int cov = ShaderCoverage();
                bool warm = IsReady(cov);
                _lblShaders.Text = warm
                    ? L.T("✔ Shaders compilés.", "✔ Shaders compiled.")
                    : PackChanged()
                    ? L.T("⚠ Les shaders ont changé (mise à jour) : recompile-les avant de jouer pour éviter les saccades. Le jeu reste caché pendant ce temps.", "⚠ The shaders changed (update): compile them again before playing to avoid stutters. The game stays hidden meanwhile.")
                    : (cov < 0
                        ? L.T("⚠ Shaders pas encore compilés : compile-les avant de jouer pour éviter les saccades. Le jeu reste caché pendant ce temps.", "⚠ Shaders not compiled yet: compile them before playing to avoid stutters. The game stays hidden meanwhile.")
                        : string.Format(CultureInfo.InvariantCulture, L.T("⚠ Shaders compilés à {0} % : compile le reste avant de jouer pour éviter les saccades. Le jeu reste caché pendant ce temps.", "⚠ Shaders {0}% compiled: compile the rest before playing to avoid stutters. The game stays hidden meanwhile."), cov));
                _lblShaders.ForeColor = warm ? Theme.Good : Theme.Warn;
                if (!warm && _hasNative && _cfg.Mode == "native")
                {
                    // Le natif a sa propre préparation : rien à faire ici avant de jouer.
                    _lblShaders.Text = L.T("Shaders du mode classique pas encore compilés. Le mode natif ne s'en sert pas.", "The classic mode's shaders are not compiled yet. Native mode does not use them.");
                    _lblShaders.ForeColor = Theme.Dim;
                }
            }
        }

        // ---------------- Dossier du jeu ----------------

        internal static string LoadGameDir(string root)
        {
            string f = Path.Combine(root, "game-dir.txt");
            if (!File.Exists(f)) return "";
            try
            {
                foreach (string line in File.ReadAllLines(f, Encoding.UTF8))
                {
                    string t = line.Trim().Trim(new[] { '"' }).TrimEnd(new[] { '\\' });
                    if (t.Length > 0) return t;
                }
            }
            catch { }
            return "";
        }

        private void BrowseGame()
        {
            using (FolderDialog d = new FolderDialog(L.T("Dossier du jeu (celui qui contient game_scarlett_master.exe)", "Game folder (the one holding game_scarlett_master.exe)"), _txtGame.Text))
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                string dir = d.SelectedPath.TrimEnd(new[] { '\\' });
                // Accepte aussi le dossier parent qui contient "Game".
                if (!File.Exists(Path.Combine(dir, "game_scarlett_master.exe")))
                {
                    string sub = Path.Combine(dir, "Game");
                    if (File.Exists(Path.Combine(sub, "game_scarlett_master.exe"))) dir = sub;
                }
                _txtGame.Text = dir;
                try { File.WriteAllText(Path.Combine(_root, "game-dir.txt"), dir + Environment.NewLine, new UTF8Encoding(false)); } catch { }
                RefreshState();
                LookAtNative();
            }
        }

        // ---------------- Mode de jeu ----------------

        // Le programme natif n'est pas dans le dossier : rien de tout cela n'est montré.
        private readonly bool _hasNative;
        private ModeBox _boxClassic, _boxNative;
        private Label _lblMode, _lblModeHint;
        private NeonBar _barMode;
        private Button _btnMode;
        // null : la réponse n'est pas encore là.
        private NativeStatus _native;
        private NativeSetup _setup;
        private System.Windows.Forms.Timer _setupTimer;
        private NeonCheck _chkSmall;
        private Label _lblSmall;
        private bool _busy, _playing, _playAfterSetup, _offerHeap;
        private int _asked;

        /// Le bouton Jouer passe par le natif. (Pas encore de réponse : c'est le départ qui demandera.)
        private bool NativeChosen { get { return _hasNative && _cfg.Mode == "native" && _setup == null && (_native == null || _native.Ready); } }

        private Card ModeCard()
        {
            Card t = new Card(L.T("Mode de jeu", "Game mode"), 2);
            t.Wide(0);
            const int gap = 10, box = (Inside - gap) / 2;
            Grid boxes = new Grid(2) { Margin = Theme.Pad(0, 4, 0, 6) };
            _boxClassic = new ModeBox(L.T("Classique", "Classic"), box) { Margin = Theme.Pad(0, 0, gap, 0), Note = L.T("Pour toutes les cartes.", "For every card.") };
            _boxNative = new ModeBox(L.T("Natif (expérimental)", "Native (experimental)"), box) { Margin = Padding.Empty };
            _boxClassic.Click += (s, e) => Pick("classic");
            _boxNative.Click += (s, e) => Pick("native");
            boxes.Controls.Add(_boxClassic, 0, 0);
            boxes.Controls.Add(_boxNative, 1, 0);
            _lblMode = Theme.Text("");
            _lblMode.MaximumSize = new Size(Theme.S(Inside), 0);
            _barMode = new NeonBar(Inside) { Visible = false, Margin = Theme.Pad(0, 4, 0, 4) };
            _lblModeHint = Theme.Small("");
            _lblModeHint.Anchor = AnchorStyles.Left;
            _btnMode = new NeonButton("", Look.Small) { Anchor = AnchorStyles.Right, Margin = Theme.Pad(8, 4, 0, 0), Visible = false };
            _btnMode.Click += (s, e) => ModeButton();
            t.Add(boxes, 0, 1, 2);
            t.Add(_lblMode, 0, 2, 2);
            t.Add(_barMode, 0, 3, 2);
            t.Controls.Add(_lblModeHint, 0, 4);
            t.Controls.Add(_btnMode, 1, 4);
            _chkSmall = new NeonCheck(L.T("Essayer quand même", "Try anyway")) { Visible = false, Checked = _cfg.NativeSmall, Margin = Theme.Pad(0, 6, 0, 0) };
            _chkSmall.CheckedChanged += (s, e) => TrySmallCard(_chkSmall.Checked);
            _lblSmall = Theme.Small(L.T("Risque de grosses saccades ou de fermeture du jeu : ta carte a moins de mémoire que ce que le mode natif utilise.", "Heavy stutter or a crash is possible: your card has less memory than native mode uses."), Inside);
            _lblSmall.Visible = false;
            t.Add(_chkSmall, 0, 5, 2);
            t.Add(_lblSmall, 0, 6, 2);
            return t;
        }

        /// Le choix est gardé ; décoché, le jeu repart en classique.
        private void TrySmallCard(bool yes)
        {
            if (_cfg.NativeSmall == yes) return;
            _cfg.NativeSmall = Native.TrySmall = yes;
            _cfg.NativeFails = 0;
            _cfg.NativeStopped = false;
            if (!yes) _cfg.Mode = "classic";
            _cfg.Save(_cfgPath);
            RefreshState();
            LookAtNative();
        }

        private void Pick(string mode)
        {
            if (mode == "native" && (_setup != null || _native == null || !_native.Ready))
            {
                // Pas encore jouable : le bouton qui y mène.
                if (_btnMode.Visible && _btnMode.Enabled) _btnMode.Focus();
                return;
            }
            if (_cfg.Mode == mode) return;
            _cfg.Mode = mode;
            _cfg.NativeFails = 0;
            _cfg.NativeStopped = false;
            ulong ram = Requirements.Ram();
            bool tell = mode == "native" && !_cfg.NativeRam && ram != 0 && ram < Requirements.Ram16;
            if (tell) _cfg.NativeRam = true;
            _cfg.Save(_cfgPath);
            RefreshState();
            ShowMode();
            if (tell) new NativeNotice(L.T("Moins de 16 Go de mémoire vive", "Less than 16 GB of memory"),
                L.T("Le natif est plus à l'aise avec 16 Go. Ferme les autres programmes avant de jouer. Si le jeu manque de mémoire, reprends le mode classique.", "Native mode is more comfortable with 16 GB. Close other programs before playing. If the game runs short of memory, go back to classic mode."), 12).Show(this);
        }

        /// Demande au programme natif où il en est, sans retenir la fenêtre.
        private void LookAtNative()
        {
            if (!_hasNative) return;
            if (_setup == null)
            {
                NativeSetup going = NativeSetup.Find(_root);
                if (going != null) { Follow(going); return; }
            }
            if (_setup != null) return;
            _native = null;
            ShowMode();
            int turn = ++_asked;
            string game = _txtGame.Text;
            ThreadPool.QueueUserWorkItem(o =>
            {
                NativeStatus s;
                try { s = Native.Status(_root, game); }
                catch (Exception ex) { s = NativeStatus.Refuse("failed", ex.Message); }
                try { BeginInvoke((Action)(() => { if (turn == _asked && _setup == null) { _native = s; ShowMode(); if (_offerHeap) { _offerHeap = false; OfferHeap(); } } })); }
                catch (InvalidOperationException) { } // fenêtre fermée entre-temps
            });
        }

        /// La carte telle que l'état la veut.
        private void ShowMode()
        {
            if (!_hasNative || _boxNative == null) return;
            NativeStatus s = _native;
            bool ready = _setup == null && s != null && s.Ready, refused = _setup == null && s != null && s.State == NativeState.Refused;
            string once = L.T("Pour les cartes NVIDIA RTX de 8\u00A0Go ou plus. À préparer une fois.", "For NVIDIA RTX cards with 8\u00A0GB or more. Prepared once.");
            string note = once, line = "", hint = "", button = "";
            Color lineColor = Theme.Ink, hintColor = Theme.Dim;
            if (_setup != null)
            {
                string step = _setup.Steps > 1 && _setup.Step > 0 ? string.Format(L.T(", étape {0} sur {1}", ", step {0} of {1}"), _setup.Step, _setup.Steps) : "";
                line = L.T("Préparation du natif", "Preparing native mode") + step + (_setup.Unknown ? "…" : string.Format(L.T(" : {0} %", ": {0}%"), _setup.Percent));
                hint = _setup.Stopping ? L.T("Arrêt en cours…", "Stopping…") : L.T("Peut être arrêtée et reprise plus tard.", "Can be stopped and resumed later.");
                button = L.T("Arrêter", "Stop");
            }
            else if (s == null) hint = L.T("Vérification…", "Checking…");
            else if (ready)
            {
                note = L.T("Pour les cartes NVIDIA RTX de 8\u00A0Go ou plus.", "For NVIDIA RTX cards with 8\u00A0GB or more.");
                line = L.T("✓ Natif prêt", "✓ Native mode ready");
                lineColor = Theme.Good;
                if (Native.SharedSaves) hint = L.T("Mêmes profils et mêmes sauvegardes dans les deux modes.", "Same profiles and same saves in both modes.");
                button = L.T("Nettoyer", "Clean up");
                if (SayStopped)
                {
                    hint = L.T("Le natif s'est arrêté pendant la dernière partie. Le mode classique reste disponible.", "Native mode stopped during the last game. Classic mode is available.");
                    hintColor = Theme.Warn;
                    button = L.T("Passer en classique", "Switch to classic");
                }
            }
            else if (refused)
            {
                if (s.Reason == "not_rtx") { note = s.Why(); hint = s.Detail; }
                else { hint = s.Why(); if (s.Reason != "no_game") hintColor = Theme.Bad; }
            }
            else if (s.State == NativeState.Stale || s.State == NativeState.Partial)
            {
                s.Words(out line, out hint, out button);
                if (s.Updated) note = L.T("Pour les cartes NVIDIA RTX de 8\u00A0Go ou plus.", "For NVIDIA RTX cards with 8\u00A0GB or more.");
                if (s.State == NativeState.Stale) hintColor = Theme.Warn;
            }
            else
            {
                hint = L.T("Environ 45 minutes, une seule fois. 10,5 Go libres nécessaires.", "About 45 minutes, only once. 10.5 GB of free space needed.");
                button = L.T("Préparer le natif", "Prepare native mode");
            }

            bool native = _cfg.Mode == "native" && (ready || (_setup == null && s == null));
            _boxNative.Note = note;
            _boxNative.Checked = native;
            _boxClassic.Checked = !native;
            _boxNative.Enabled = !refused;
            _boxNative.Cursor = ready ? Cursors.Hand : Cursors.Default;
            int tall = Math.Max(_boxClassic.Wanted(), _boxNative.Wanted());
            _boxClassic.Height = _boxNative.Height = tall;

            _lblMode.Text = line;
            _lblMode.ForeColor = lineColor;
            _lblMode.Visible = line.Length > 0;
            _barMode.Visible = _setup != null;
            if (_setup != null)
            {
                ProgressBarStyle style = _setup.Unknown ? ProgressBarStyle.Marquee : ProgressBarStyle.Continuous;
                if (_barMode.Style != style) _barMode.Style = style;
                _barMode.Value = _setup.Percent;
            }
            // Seulement pour la mémoire de la carte : les autres refus sont de vrais empêchements.
            _chkSmall.Visible = _lblSmall.Visible = _setup == null && (s != null && s.Reason == "card_memory" || Native.SmallCard && _cfg.NativeSmall && s != null && s.Reason != "not_rtx");
            _chkSmall.Checked = _cfg.NativeSmall;
            _chkSmall.Enabled = !_busy;
            _btnMode.Text = button;
            _btnMode.Visible = button.Length > 0;
            _btnMode.Enabled = _setup != null ? !_setup.Stopping : !_busy && _preload == null && _bench == null;
            _lblModeHint.MaximumSize = new Size(Theme.S(Inside) - (button.Length > 0 ? _btnMode.GetPreferredSize(Size.Empty).Width + _btnMode.Margin.Horizontal : 0), 0);
            _lblModeHint.Text = hint;
            _lblModeHint.ForeColor = hintColor;
        }

        /// La dernière partie native s'est arrêtée d'elle-même : à dire, sans rien changer au choix du joueur.
        private bool SayStopped { get { return _cfg.NativeStopped && _cfg.Mode == "native" && _native != null && _native.Ready && !(Native.SmallCard && _cfg.NativeSmall); } }

        private void ModeButton()
        {
            if (_setup != null) { _playAfterSetup = false; _setup.Stop(); ShowMode(); return; }
            if (_native == null) return;
            if (SayStopped) Pick("classic"); else if (_native.Ready) CleanNative(); else StartSetup();
        }

        private void StartSetup()
        {
            if (Benchmark.GameRunning())
            {
                NeonMessage.Show(this, L.T("Ferme le jeu avant de préparer le natif.", "Close the game before preparing native mode."), "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Information);
                return;
            }
            _btnMode.Enabled = false;
            string game = _txtGame.Text;
            ThreadPool.QueueUserWorkItem(o =>
            {
                NativeSetup made = null;
                string why = "";
                try
                {
                    // La liste de pipelines connus sert aussi au natif.
                    PipelineList.Merge(PipelineDir, Benchmark.GameRunning);
                    made = NativeSetup.Start(_root, game);
                }
                catch (Exception ex) { why = ex.Message; }
                try
                {
                    BeginInvoke((Action)(() =>
                    {
                        if (made != null) { _cfg.NativeFails = 0; _cfg.Save(_cfgPath); Follow(made); return; }
                        ShowMode();
                        NeonMessage.Show(this, L.T("Préparation impossible :\n", "Could not prepare native mode:\n") + why, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
                    }));
                }
                catch (InvalidOperationException) { if (made != null) made.StopAndWait(3000); }
            });
        }

        private void Follow(NativeSetup setup)
        {
            _setup = setup;
            _asked++;
            if (_setupTimer == null)
            {
                _setupTimer = new System.Windows.Forms.Timer { Interval = 500 };
                _setupTimer.Tick += (s, e) => { if (_setup != null && _setup.Poll()) SetupEnded(); else ShowMode(); };
            }
            _setupTimer.Start();
            RefreshState();
            ShowMode();
        }

        private void SetupEnded()
        {
            int code = _setup.Code;
            bool play = _playAfterSetup;
            _setupTimer.Stop();
            _setup = null;
            _playAfterSetup = false;
            _offerHeap = code == 0 && !play;
            RefreshState();
            LookAtNative();
            if (play) { PlayClassic(); return; }
            // 0 : prêt ; 4 : pas fini, la carte propose de reprendre ; -1 : le code n'est pas connu, la carte dira l'état.
            if (code == 0 || code == 4 || code == -1) return;
            string log = Native.ReadLog(Native.SetupLog(_root)), why = Native.NotUsed(log);
            if (why.Length == 0) why = Native.LastLine(log);
            NeonMessage.Show(this, L.T("La préparation du natif n'a pas pu aller au bout :\n", "Native mode could not be prepared:\n") + why +
                L.T("\n\nLe mode classique n'est pas touché. Journal : ", "\n\nClassic mode is not affected. Log: ") + Native.SetupLog(_root), "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
        }

        /// À la fin de la préparation : sans cette place, la carte peut s'arrêter en pleine partie. Jamais sans demander.
        private void OfferHeap()
        {
            if (!Native.HeapLow(_native) || !File.Exists(Native.GameProgram(_root))) return;
            if (NeonMessage.Show(this, string.Format(L.T("Le natif est prêt. Il reste un réglage du pilote NVIDIA, à faire une seule fois.\n\nLe pilote ne réserve que {0} Mo aux shaders du natif. C'est trop peu : le jeu peut s'arrêter en pleine partie. Il en faut {1}.\n\nLe corriger maintenant ? Windows demandera les droits administrateur.",
                    "Native mode is ready. One NVIDIA driver setting is left, needed only once.\n\nThe driver sets aside only {0} MB for native mode's shaders. That is too little: the game may stop while playing. It takes {1}.\n\nFix it now? Windows will ask for administrator rights."), _native.HeapMb, Native.HeapWanted()),
                "Amertune", MessageBoxButtons.YesNo, MessageBoxIcon.Warning) != DialogResult.Yes) return;
            try
            {
                bool done = Native.FixHeap(_root);
                NeonMessage.Show(this, done ? L.T("C'est fait.", "Done.") : L.T("Le pilote a refusé ce réglage. VÉRIFIER MON PC permet de réessayer.", "The driver refused this setting. CHECK MY PC lets you try again."),
                    "Amertune", MessageBoxButtons.OK, done ? MessageBoxIcon.Information : MessageBoxIcon.Warning);
            }
            catch (System.ComponentModel.Win32Exception ex)
            {
                // 1223 : la demande de droits administrateur a été refusée.
                if (ex.NativeErrorCode != 1223) NeonMessage.Show(this, L.T("Réglage impossible :\n", "Could not change it:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }

        private void CleanNative()
        {
            if (NeonMessage.Show(this, L.T("Effacer la préparation du natif ?\n\nSeuls les fichiers fabriqués pour lui sur ce PC sont supprimés. Tes sauvegardes, tes profils et le mode classique ne sont pas touchés.\nPour rejouer en natif, il faudra tout préparer de nouveau, environ 45 minutes.",
                    "Delete what was prepared for native mode?\n\nOnly the files made for it on this PC are removed. Your saves, your profiles and classic mode are not touched.\nTo play in native mode again, everything has to be prepared again, about 45 minutes."),
                "Amertune", MessageBoxButtons.YesNo, MessageBoxIcon.Warning, MessageBoxDefaultButton.Button2) != DialogResult.Yes) return;
            if (Benchmark.GameRunning())
            {
                NeonMessage.Show(this, L.T("Ferme le jeu avant de nettoyer.", "Close the game before cleaning up."), "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Information);
                return;
            }
            SetBusy(true, L.T("Nettoyage du natif…", "Cleaning up native mode…"));
            _progress.Style = ProgressBarStyle.Marquee;
            string game = _txtGame.Text;
            ThreadPool.QueueUserWorkItem(o =>
            {
                string said;
                bool done;
                try { done = Native.Clean(_root, game, out said); }
                catch (Exception ex) { done = false; said = ex.Message; }
                try
                {
                    BeginInvoke((Action)(() =>
                    {
                        _progress.Style = ProgressBarStyle.Blocks;
                        if (done) { _cfg.Mode = "classic"; _cfg.Save(_cfgPath); }
                        SetBusy(false, done ? said : "");
                        LookAtNative();
                        if (!done) NeonMessage.Show(this, L.T("Nettoyage impossible :\n", "Could not clean up:\n") + said, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
                    }));
                }
                catch (InvalidOperationException) { }
            });
        }

        private void PauseThenPlay()
        {
            if (NeonMessage.Show(this, L.T("Le natif est en cours de préparation.\n\nLa mettre en pause et jouer en classique ? Elle reprendra où elle s'est arrêtée.",
                    "Native mode is being prepared.\n\nPause that and play in classic mode? It will go on from where it stopped."),
                "Amertune", MessageBoxButtons.YesNo, MessageBoxIcon.Information) != DialogResult.Yes) return;
            if (_setup == null) { PlayClassic(); return; }
            _playAfterSetup = true;
            _setup.Stop();
            ShowMode();
        }

        /// Le même chemin que le raccourci : ce lanceur, avec --natif. Il rend 3 quand c'est au classique de jouer.
        private void PlayNative()
        {
            Process start;
            try { start = Process.Start(new ProcessStartInfo(Application.ExecutablePath, NativeStart.Option) { UseShellExecute = false, WorkingDirectory = _root }); }
            catch (Exception) { PlayClassic(); return; }
            _playing = true;
            SetBusy(true, "");
            _progress.Style = ProgressBarStyle.Marquee;
            _lblStatus.Text = L.T("Lancement en natif… le lanceur se fermera dès que le jeu s'affiche.", "Launching in native mode… the launcher closes as soon as the game shows up.");
            System.Windows.Forms.Timer timer = new System.Windows.Forms.Timer { Interval = 500 };
            timer.Tick += (s, e) =>
            {
                bool alive;
                if (!start.HasExited)
                {
                    if (Native.Shown(out alive)) { timer.Stop(); Close(); }
                    return;
                }
                timer.Stop();
                int code = start.ExitCode;
                start.Dispose();
                _playing = false;
                _progress.Style = ProgressBarStyle.Blocks;
                SetBusy(false, "");
                // Le départ a pu changer ces deux-là dans le fichier.
                Config now = Config.Load(_cfgPath);
                _cfg.Mode = now.Mode;
                _cfg.NativeFails = now.NativeFails;
                _cfg.NativeStopped = now.NativeStopped;
                _cfg.NativeSmall = Native.TrySmall = now.NativeSmall;
                RefreshState();
                ShowMode();
                if (code == Native.Classic) PlayClassic(); else LookAtNative();
            };
            timer.Start();
        }

        // ---------------- Lancement ----------------

        private void Play()
        {
            if (_preload != null || _playing) return;
            if (_hasNative && Benchmark.GameRunning())
            {
                NeonMessage.Show(this, L.T("Une partie est déjà ouverte. Il faut la fermer avant de relancer le jeu.", "A game is already open. Close it before starting the game again."), "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Information);
                return;
            }
            if (_setup != null) { PauseThenPlay(); return; }
            if (!WarnSmallCard()) return;
            if (NativeChosen) { PlayNative(); return; }
            PlayClassic();
        }

        private void PlayClassic()
        {
            PlaceShaders();
            SayShaderProblem();
            if (!HasWarmCache())
            {
                DialogResult r = NeonMessage.Show(this,
                    (PackChanged()
                        ? L.T("Les shaders ont changé avec la mise à jour : ils doivent être recompilés.\n\n", "The shaders changed with the update: they must be compiled again.\n\n")
                        : L.T("Les shaders ne sont pas encore compilés.\n\n", "The shaders are not compiled yet.\n\n")) +
                    L.T("Jouer sans les compiler peut provoquer de fortes saccades.\nLa compilation se fait en arrière-plan, puis le jeu démarre tout seul.\n\nOui = compiler puis jouer (conseillé)\nNon = jouer quand même\nAnnuler = retour",
                        "Playing without compiling them can cause heavy stutters.\nCompiling runs in the background, then the game starts by itself.\n\nYes = compile, then play (recommended)\nNo = play anyway\nCancel = back"),
                    "Amertune", MessageBoxButtons.YesNoCancel, MessageBoxIcon.Warning);
                if (r == DialogResult.Cancel) return;
                if (r == DialogResult.Yes) { CompileShaders(true); return; }
            }
            Prepare(Launch);
        }

        /// Prévient une fois par réglage le joueur dont la carte a 6 Go ou moins. Faux : il a fermé la fenêtre, on ne continue pas.
        private bool WarnSmallCard()
        {
            if (!VramWarning.Needed(_cfg, Gpu.VramBytes)) return true;
            DialogResult r = VramWarning.Ask(this, Gpu.VramBytes);
            if (r == DialogResult.Cancel) return false;
            VramWarning.Seen(_cfg);
            if (r == DialogResult.Yes)
            {
                VramWarning.Lighten(_cfg, Gpu.IsNvidia);
                _loading = true;
                _cbUpscaler.SelectedIndex = _cfg.Upscaler == "dlss" ? 0 : 1;
                _cbScale.SelectedIndex = Array.IndexOf(Scales, _cfg.Scale);
                _loading = false;
            }
            _cfg.Save(_cfgPath);
            RefreshState();
            return true;
        }

        /// Ce qui génère les images avec les réglages actuels.
        private string Generator() { return Generator(_cfg); }

        internal static string Generator(Config cfg)
        {
            if (cfg.FrameGen == "off") return "off";
            if (Gpu.IsNvidia) return "dlss";
            return cfg.FrameGen == "2x" ? "fsr" : "mvfg";
        }

        /// Vérifie le processeur, télécharge ce qui manque, puis appelle next(exe, jeu, générateur).
        private void Prepare(Action<string, string, string> next)
        {
            string game = _txtGame.Text;
            string fam = ChosenFamily();
            bool fallback;
            string exe = ExeFor(fam, out fallback);

            if (!Cpu.Supports(fam))
            {
                DialogResult r = NeonMessage.Show(this,
                    L.T("Ce processeur ne semble pas avoir les instructions de la famille choisie : le jeu risque de planter au démarrage.\n\nLancer quand même ?",
                        "This processor does not seem to have the chosen family's instructions: the game may crash at start.\n\nLaunch anyway?"),
                    "Amertune", MessageBoxButtons.YesNo, MessageBoxIcon.Warning);
                if (r != DialogResult.Yes) return;
            }

            // Ce dont la configuration a besoin.
            string generator = Generator();
            bool needDlss = _cfg.Upscaler == "dlss";
            bool needStreamline = generator == "dlss";
            bool needMfg = generator == "dlss" && !Gpu.IsAdaOrNewer;
            bool needFsr = _cfg.Upscaler == "fsr" || generator == "fsr";

            if (needDlss && !Gpu.IsNvidia)
            {
                NeonMessage.Show(this, L.T("DLSS demande une carte NVIDIA : choisis FSR.", "DLSS needs an NVIDIA card: pick FSR."), "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Information);
                return;
            }

            SetBusy(true, L.T("Vérification des fichiers…", "Checking files…"));
            Thread t = new Thread(() =>
            {
                try
                {
                    Downloader.Install(_root, needDlss, needStreamline, needFsr, needMfg, (p, txt) => BeginInvoke((Action)(() =>
                    {
                        _progress.Value = Math.Max(0, Math.Min(100, p));
                        _lblStatus.Text = txt;
                    })));
                    BeginInvoke((Action)(() => { SetBusy(false, ""); next(exe, game, generator); }));
                }
                catch (Exception ex)
                {
                    BeginInvoke((Action)(() =>
                    {
                        SetBusy(false, "");
                        NeonMessage.Show(this, L.T("Téléchargement impossible :\n", "Download failed:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
                    }));
                }
            });
            t.IsBackground = true;
            t.Start();
        }

        // ---------------- Mises à jour ----------------

        private void CheckForUpdate()
        {
            Thread t = new Thread(() =>
            {
                Updater.Release r = Updater.Latest();
                if (r == null || !Updater.IsNewer(r.Version, Updater.InstalledVersion(_root))) return;
                try
                {
                    BeginInvoke((Action)(() =>
                    {
                        _latest = r;
                        _btnUpdate.Text = string.Format(L.T("Nouvelle version {0} disponible : mettre à jour", "New version {0} available: update"), r.Tag);
                        _btnUpdate.Visible = true;
                    }));
                }
                catch { }
            });
            t.IsBackground = true;
            t.Start();
        }

        private void RunUpdate()
        {
            if (_latest == null) return;
            if (Benchmark.GameRunning())
            {
                NeonMessage.Show(this, L.T("Ferme le jeu avant de mettre à jour.", "Close the game before updating."), "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Information);
                return;
            }
            _btnUpdate.Enabled = false;
            SetBusy(true, L.T("Téléchargement de la mise à jour…", "Downloading the update…"));
            Updater.Release r = _latest;
            Thread t = new Thread(() =>
            {
                try
                {
                    Updater.Apply(_root, r, (p, txt) => BeginInvoke((Action)(() =>
                    {
                        _progress.Value = Math.Max(0, Math.Min(100, p));
                        _lblStatus.Text = txt;
                    })));
                    BeginInvoke((Action)(() =>
                    {
                        NeonMessage.Show(this, string.Format(L.T("Mise à jour {0} installée. Le lanceur va redémarrer.", "Update {0} installed. The launcher will restart."), r.Tag), "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Information);
                        try { Process.Start(Path.Combine(_root, "AmertuneLauncher.exe")); } catch { }
                        Close();
                    }));
                }
                catch (Exception ex)
                {
                    BeginInvoke((Action)(() =>
                    {
                        SetBusy(false, "");
                        _btnUpdate.Enabled = true;
                        NeonMessage.Show(this, L.T("Mise à jour impossible :\n", "Update failed:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
                    }));
                }
            });
            t.IsBackground = true;
            t.Start();
        }

        private void OpenShortcutMaker()
        {
            if (!_ready)
            {
                NeonMessage.Show(this, L.T("Choisis d'abord le dossier du jeu.", "Pick the game folder first."), "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Information);
                return;
            }
            // (Le raccourci garde les réglages de maintenant.)
            if (!WarnSmallCard()) return;
            using (ShortcutDialog d = new ShortcutDialog(_cfg))
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
            }
            _loading = true; _chkIntro.Checked = _cfg.SkipIntro; _loading = false;
            _cfg.Save(_cfgPath);
            // Le .cmd direct a besoin des fichiers téléchargés et des réglages actuels.
            Prepare((exe, game, generator) =>
            {
                try
                {
                    Dictionary<string, string> env = null;
                    List<string> args = null;
                    if (_cfg.Bypass) BuildCommand(exe, game, generator, out env, out args);
                    string lnk = ShortcutMaker.Write(_root, _cfg, exe, env, args);
                    NeonMessage.Show(this, L.T("Raccourci créé sur le Bureau :\n", "Shortcut created on the desktop:\n") + lnk +
                        L.T("\n\nSi tu changes de réglages ici, recrée-le pour qu'il les prenne.", "\n\nIf you change settings here, create it again so it picks them up.") +
                        (_hasNative ? L.T(" Le choix Classique ou Natif, lui, est suivi tout seul.", " The Classic or Native choice is followed by itself.") : ""),
                        "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Information);
                }
                catch (Exception ex)
                {
                    NeonMessage.Show(this, L.T("Création impossible :\n", "Could not create it:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
                }
            });
        }

        private void SetBusy(bool busy, string text)
        {
            _busy = busy;
            _btnPlay.Enabled = !busy && _ready;
            _btnShortcut.Enabled = !busy;
            if (_preload == null) _btnShaders.Enabled = !busy && _ready && _setup == null;
            _btnBench.Enabled = !busy && _ready && _setup == null;
            ShowMode();
            _progress.Visible = busy;
            _progress.Value = 0;
            _lblStatus.Text = text;
        }

        private void Launch(string exe, string game, string generator)
        {
            Dictionary<string, string> env;
            List<string> args;
            BuildCommand(exe, game, generator, out env, out args);
            PipelineList.Merge(PipelineDir, Benchmark.GameRunning);
            SetBusy(true, "");
            LaunchWith(exe, env, args);
        }

        /// Variables et arguments de lancement, d'après les réglages ; sert au lancement et aux .cmd générés.
        private void BuildCommand(string exe, string game, string generator, out Dictionary<string, string> env, out List<string> args)
        {
            BuildCommand(_root, _cfg, exe, game, generator, out env, out args);
        }

        internal static void BuildCommand(string root, Config cfg, string exe, string game, string generator, out Dictionary<string, string> env, out List<string> args)
        {
            string bin = Path.Combine(root, "bin");
            foreach (string sub in new[] { "cache", "data", "logs", "mods" })
                Directory.CreateDirectory(Path.Combine(root, sub));

            // Le jeu toujours sur la carte graphique dédiée (portables).
            try
            {
                using (RegistryKey k = Registry.CurrentUser.CreateSubKey(@"Software\Microsoft\DirectX\UserGpuPreferences"))
                    k.SetValue(Path.GetFullPath(exe), "GpuPreference=2;SwapEffectUpgradeEnable=1;", RegistryValueKind.String);
            }
            catch { }

            env = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            Rectangle scr = Screen.PrimaryScreen.Bounds;

            // Dossiers
            env["LARP_GAME_DIR"] = game;
            env["LARP_CACHE_DIR"] = Path.Combine(root, "cache");
            env["LARP_DATA_DIR"] = Path.Combine(root, "data");
            env["LARP_DLSS_PATH"] = Path.Combine(bin, "dlss");
            env["LARP_FSR_PATH"] = Path.Combine(bin, "fsr");
            env["LARP_STREAMLINE_DIR"] = Path.Combine(bin, "streamline");
            env["LARP_SDL_PATH"] = bin;
            string sr = Path.Combine(bin, "shader-replace");
            if (Directory.Exists(sr)) env["LARP_SHADER_REPLACE"] = sr;
            // Les mods et MFG Unlocker voient toujours "larp.exe", quel que soit le nom de l'exe.
            if (!string.Equals(Path.GetFileName(exe), "larp.exe", StringComparison.OrdinalIgnoreCase))
                env["LARP_HOST_NAME"] = "larp.exe";

            // Streaming, comme AMER
            long freeGb = 0;
            try { freeGb = new DriveInfo(Path.GetPathRoot(Path.GetFullPath(root))).AvailableFreeSpace >> 30; } catch { }
            env["MIMALLOC_PURGE_DELAY"] = "10";
            env["LARP_DSTORAGE_CACHE_GB"] = DstorageCapGb(freeGb).ToString(CultureInfo.InvariantCulture);
            env["LARP_DSTORAGE_WORKERS"] = Math.Max(2, Math.Min(4, Environment.ProcessorCount / 3)).ToString(CultureInfo.InvariantCulture);
            env["LARP_DSTORAGE_STAGING_MB"] = "32";
            env["LARP_KEEP_WORLD_LOAD"] = "1";
            env["LARP_XMA_PRIORITY"] = "1";
            env["LARP_TITLE_WATCHDOG"] = "0";
            env["LARP_SEND_AS_PREPARED"] = "0";
            env["LARP_HOST_FLOAT"] = "1";
            env["LARP_DRIVER_CACHE_QUIET"] = "1";
            env["LARP_ASYNC_RESIDENT"] = "1";

            // Optimisations amertune
            // Jamais sous 0.5 : en dessous, personnages grossiers, monde clairsemé (AURA).
            // amertune 2026-12-22 : baisse sous 23 images/s, jamais sous 0.6 sauf sous
            // 21 images/s, et jamais sous 0.5 (voitures qui disparaissaient en ville à 0.5).
            env["LARP_DYN_LOD"] = "23,27,0.5,1,0.6,21";
            // Frame gen : tient 16 images sans profondeur ni vecteurs avant de lâcher (8 par défaut ; moins de décrochages en ville).
            env["LARP_SL_FG_GRACE"] = "16";
            env["LARP_FRAME_THREAD_PRIORITY"] = "1";
            if (!Cpu.IsAmd)
            {
                // Instructions AMD de la console absentes des Intel : remplacées à leur première faute (AURA).
                env["LARP_SSE4A_PATCH"] = "1";
                env["LARP_MWAITX_PATCH"] = "1";
                env["LARP_CLZERO_PATCH"] = "1";
                env["LARP_CLZERO_PTR_LOOP"] = "1";
            }

            // Verrous mémoire vidéo, comme AMER
            args = new List<string> { "run", "\"" + Path.Combine(game, "game_scarlett_master.exe") + "\"", "--console", cfg.Console, "--execute" };
            if (cfg.VramLock == "6")
            {
                env["LARP_TIER_A_TUNE"] = "1";
                env["LARP_UI_HALF"] = "1";
            }
            else if (cfg.VramLock == "8")
            {
                env["LARP_UI_HALF"] = "0";
                env["LARP_KEPT_MIPS_MB"] = "0";
                args.Add("--card-budget");
                args.Add("6400");
            }
            else env["LARP_UI_HALF"] = "0";

            // Image
            env["LARP_DISPLAY_MODE"] = "fullscreen";
            env["LARP_RESOLUTION"] = cfg.Resolution != "native" && Resolutions.Contains(cfg.Resolution)
                ? cfg.Resolution
                : scr.Width.ToString(CultureInfo.InvariantCulture) + "x" + scr.Height.ToString(CultureInfo.InvariantCulture);
            // Extensions : seulement si l'utilisateur dit les posséder (leurs fichiers doivent être dans le dossier du jeu).
            if (cfg.OwnsDlc) env["LARP_OWNED"] = "9PN4LLBR8RCH,9PLVSSH8849X";
            // Statut Discord (jeu, mission en cours, temps de session) : toujours actif.
            if (DiscordAppId.Length > 0) { env["LARP_DISCORD"] = "1"; env["LARP_DISCORD_APP_ID"] = DiscordAppId; }
            env["LARP_FORCE_AF"] = "8";
            env["LARP_PROMPTS"] = "auto";
            env["LARP_UPSCALER"] = cfg.Upscaler;
            if (cfg.Upscaler != "off")
            {
                env["LARP_UPSCALER_SCALE"] = cfg.Scale;
                env["LARP_SHARPENING"] = (cfg.Sharpening / 10.0).ToString("0.0", CultureInfo.InvariantCulture);
            }
            env["LARP_FRAME_RATE"] = "60";

            // Génération d'images
            env["LARP_FRAME_GENERATION"] = cfg.FrameGen;
            if (generator == "off")
            {
                env["LARP_PRESENT_QUEUE"] = Gpu.IsNvidia ? "1" : "0";
                env["LARP_REFLEX"] = "off";
            }
            else
            {
                env["LARP_FRAME_GENERATOR"] = generator;
                env["LARP_PRESENT_QUEUE"] = "1";
                if (generator == "mvfg") env["LARP_FG_TURN_RESET"] = "8";
                if (generator == "dlss")
                {
                    env["LARP_REFLEX"] = "boost";
                    if (cfg.FrameGen != "2x" || !Gpu.IsAdaOrNewer) env["LARP_MFG_UNLOCKER"] = "1";
                    if (!Gpu.IsAdaOrNewer)
                    {
                        // RTX 20/30 : Streamline depuis bin\dlss, à côté de nvngx_dlssg.dll.
                        string dlss = Path.Combine(bin, "dlss");
                        foreach (string dll in new[] { "sl.interposer.dll", "sl.common.dll", "sl.dlss_g.dll", "sl.reflex.dll", "sl.pcl.dll" })
                        {
                            try
                            {
                                string src = Path.Combine(bin, @"streamline\" + dll), dst = Path.Combine(dlss, dll);
                                if (File.Exists(src) && !File.Exists(dst)) File.Copy(src, dst, false);
                            }
                            catch { }
                        }
                        env["LARP_STREAMLINE_DIR"] = dlss;
                        env["LARP_FG_BACKEND"] = "streamline";
                    }
                }
            }

            // Variables en plus, au choix de chacun : une ligne NOM=valeur par variable dans
            // amertune-env.ini, à côté du lanceur. Elles passent après celles du lanceur.
            string extra = Path.Combine(root, "amertune-env.ini");
            if (File.Exists(extra))
            {
                try
                {
                    foreach (string raw in File.ReadAllLines(extra, Encoding.UTF8))
                    {
                        string line = raw.Trim();
                        if (line.Length == 0 || line.StartsWith(";") || line.StartsWith("#")) continue;
                        int eq = line.IndexOf('=');
                        if (eq > 0) env[line.Substring(0, eq).Trim()] = line.Substring(eq + 1).Trim();
                    }
                }
                catch { }
            }

            if (cfg.SkipIntro) { args.Add("--"); args.Add("-skipToIIS"); }
        }

        // Tenu tant qu'on attend la fenêtre du jeu : un arrêt au démarrage se dit ici, pas dans une seconde fenêtre.
        private Mutex _starting;

        private void LaunchWith(string exe, Dictionary<string, string> env, List<string> args)
        {
            string log = PlayLogs.Last(_root, PlayLogs.Classic);
            PlayLogs.Rotate(_root, PlayLogs.Classic);
            if (_starting == null) _starting = new Mutex(false, AfterGame.Starting);
            ProcessStartInfo psi = new ProcessStartInfo
            {
                FileName = "cmd.exe",
                // Le lanceur sera fermé quand le jeu s'arrêtera : c'est cmd qui regarde comment (AfterGame).
                Arguments = string.Format("/c \"\"{0}\" {1} > \"{2}\" 2>&1 & call start \"\" \"{3}\" {4} %^errorlevel%\"", exe, string.Join(" ", args), log, Application.ExecutablePath, AfterGame.Option),
                WorkingDirectory = _root,
                UseShellExecute = false,
                CreateNoWindow = true
            };
            List<string> stale = new List<string>();
            foreach (string k in psi.EnvironmentVariables.Keys)
                if (k.StartsWith("LARP_", StringComparison.OrdinalIgnoreCase) || k.Equals("MIMALLOC_PURGE_DELAY", StringComparison.OrdinalIgnoreCase)) stale.Add(k);
            foreach (string k in stale) psi.EnvironmentVariables.Remove(k);
            foreach (var kv in env) psi.EnvironmentVariables[kv.Key] = kv.Value;

            Process shell;
            try { shell = Process.Start(psi); }
            catch (Exception ex)
            {
                Started();
                SetBusy(false, "");
                NeonMessage.Show(this, L.T("Lancement impossible :\n", "Launch failed:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
                return;
            }

            _progress.Style = ProgressBarStyle.Marquee;
            _lblStatus.Text = L.T("Lancement… le lanceur se fermera dès que le jeu s'affiche.", "Launching… the launcher closes as soon as the game shows up.");
            WaitForGame(shell, exe, log);
        }

        private void Started() { if (_starting != null) { _starting.Dispose(); _starting = null; } }

        private void StoppedAtStart(string log)
        {
            // Le jeu vient de le dire lui-même : une autre partie tient les sauvegardes.
            if (Native.ReadLog(log).Contains("already open with these saves")) return;
            RunEnd end = RunEnd.Read(_root, null);
            if (end.How == RunEnd.Kind.Unsupported)
            {
                using (CrashDialog d = new CrashDialog(_root, end)) d.ShowDialog(this);
                return;
            }
            if (NeonMessage.Show(this,
                L.T("Le jeu s'est arrêté avant d'afficher sa fenêtre. Fin du journal :\n\n", "The game stopped before showing its window. End of the log:\n\n") + LogTail(log)
                    + L.T("\n\nPréparer un rapport ?", "\n\nPrepare a report?"),
                "Amertune", MessageBoxButtons.YesNo, MessageBoxIcon.Error) == DialogResult.Yes)
                ReportDialog.Open(this, _root, end, "", Report.TypeNoStart);
        }

        /// Pour tout le reste : images par seconde basses, bug d'image, jeu qui ne se lance pas.
        private void ReportProblem()
        {
            ReportDialog.Open(this, _root, RunEnd.Read(_root, null), "", null);
        }

        /// Attend la fenêtre du jeu, puis ferme le lanceur. Si le jeu s'arrête avant, on reste ouvert et on le dit.
        private void WaitForGame(Process shell, string exe, string log)
        {
            string name = Path.GetFileNameWithoutExtension(exe);
            DateTime start = DateTime.Now;
            System.Windows.Forms.Timer timer = new System.Windows.Forms.Timer { Interval = 500 };
            timer.Tick += (s, e) =>
            {
                bool shown = false, alive = false;
                foreach (Process p in Process.GetProcessesByName(name))
                {
                    try
                    {
                        alive = true;
                        p.Refresh();
                        if (p.MainWindowHandle != IntPtr.Zero) shown = true;
                    }
                    catch { }
                    finally { p.Dispose(); }
                }
                if (shown)
                {
                    timer.Stop();
                    Close();
                    return;
                }
                bool shellDone = false;
                try { shellDone = shell.HasExited; } catch { }
                if (shellDone && !alive)
                {
                    timer.Stop();
                    _progress.Style = ProgressBarStyle.Blocks;
                    SetBusy(false, "");
                    StoppedAtStart(log);
                    Started();
                    return;
                }
                // Sécurité : au bout de 10 minutes on ferme quand même (compilation des shaders très longue).
                if ((DateTime.Now - start).TotalMinutes > 10 && alive) { timer.Stop(); Close(); }
            };
            timer.Start();
        }

        // ---------------- Benchmark ----------------

        private static string BenchText { get { return "BENCHMARK"; } }

        private void StartBenchmark()
        {
            if (_preload != null || _bench != null) return;
            if (Benchmark.GameRunning())
            {
                NeonMessage.Show(this, L.T("Ferme le jeu avant de lancer le benchmark.", "Close the game before starting the benchmark."), "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Information);
                return;
            }
            BenchmarkPlan plan;
            using (BenchmarkSetup d = new BenchmarkSetup(Resolutions, _cfg.Resolution, NativeText(), !SceneLoaded(), _cfg.Console, NativeChosen, _hasNative, NativeAbsent()))
            {
                if (d.ShowDialog(this) != DialogResult.OK) return;
                plan = d.Plan;
            }
            if (plan.UsesClassic && !HasWarmCache())
            {
                DialogResult r = NeonMessage.Show(this,
                    L.T("Les shaders ne sont pas prêts : la mesure serait faussée.\n\nOui = les compiler, puis ouvrir le benchmark (conseillé)\nNon = continuer : le jeu les termine avant de commencer la mesure, ce qui peut être long\nAnnuler = retour",
                        "The shaders are not ready: the figures would be wrong.\n\nYes = compile them, then open the benchmark (recommended)\nNo = go on: the game finishes them before measuring starts, which can take long\nCancel = back"),
                    "Amertune", MessageBoxButtons.YesNoCancel, MessageBoxIcon.Warning);
                if (r == DialogResult.Yes) CompileShaders(false, true);
                if (r != DialogResult.No) return;
            }
            SetBusy(true, L.T("Vérification de la carte graphique…", "Checking the graphics card…"));
            Thread t = new Thread(() =>
            {
                List<string> busy = GpuUse.Others();
                try
                {
                    BeginInvoke((Action)(() =>
                    {
                        SetBusy(false, "");
                        if (busy.Count > 0 && NeonMessage.Show(this,
                            string.Format(L.T("Déjà en train d'utiliser la carte graphique : {0}.\n\nFerme-le avant de mesurer, sinon le résultat sera trop bas.\n\nContinuer quand même ?",
                                "Already using the graphics card: {0}.\n\nClose it before measuring, or the result will be too low.\n\nContinue anyway?"), string.Join(", ", busy.ToArray())),
                            "Amertune", MessageBoxButtons.YesNo, MessageBoxIcon.Warning, MessageBoxDefaultButton.Button2) != DialogResult.Yes) return;
                        RunBenchmark(plan);
                    }));
                }
                catch (InvalidOperationException) { }   // le lanceur a été fermé entre-temps
            });
            t.IsBackground = true;
            t.Start();
        }

        /// Pourquoi le natif ne peut pas être mesuré maintenant ; vide s'il est prêt.
        private string NativeAbsent()
        {
            if (_hasNative && _setup == null && _native != null && _native.Ready) return "";
            if (_native != null && _native.State == NativeState.Refused) return L.T("Pas disponible sur ce PC.", "Not available on this PC.");
            return L.T("À préparer d'abord dans le lanceur.", "To be prepared in the launcher first.");
        }

        private void RunBenchmark(BenchmarkPlan plan)
        {
            // (Prepare lit les réglages avant de rendre la main : les fichiers de toutes les étapes.)
            With(plan.Needs, () => Prepare((exe, game, generator) =>
            {
                Benchmark b = new Benchmark(_root, exe, plan, step =>
                {
                    Dictionary<string, string> env = null;
                    List<string> args = null;
                    With(step, () => { if (step.Native) Native.Measured(_root, game, _cfg, out env, out args); else BuildCommand(exe, game, Generator(), out env, out args); });
                    // Le passage de l'intro change le menu : le benchmark part toujours du même.
                    int skip = args.IndexOf("--");
                    if (skip >= 0) args.RemoveRange(skip, args.Count - skip);
                    return new KeyValuePair<Dictionary<string, string>, List<string>>(env, args);
                });
                b.Prepare = plan.UsesClassic && !SceneLoaded();
                b.Prepared += SaveSceneMark;
                b.Progress += text => { _lblStatus.Text = text; };
                b.Ended += error => BenchmarkEnded(b, error);
                _bench = b;
                SetBusy(true, "");
                _progress.Style = ProgressBarStyle.Marquee;
                _btnUpdate.Enabled = false;
                _btnBench.Text = L.T("ARRÊTER", "STOP");
                _btnBench.Enabled = true;
                b.Start();
            }));
        }

        /// Fait `then` avec les réglages d'une étape, sans toucher à ceux du joueur.
        private void With(BenchmarkStep step, Action then)
        {
            Config mine = _cfg;
            try
            {
                if (step != null) { _cfg = mine.Copy(); step.Into(_cfg); }
                then();
            }
            finally { _cfg = mine; }
        }

        private void BenchmarkEnded(Benchmark b, string error)
        {
            _bench = null;
            if (IsDisposed || Disposing) return;
            _progress.Style = ProgressBarStyle.Blocks;
            SetBusy(false, "");
            _btnUpdate.Enabled = true;
            _btnBench.Text = BenchText;
            RefreshState();
            // (Avec un résultat, la fenêtre du résultat le rappelle.)
            if (error == null && b.Kept.Count == 0) error = L.T("Benchmark arrêté.", "Benchmark stopped.");
            if (error != null)
                NeonMessage.Show(this, error + (b.Kept.Count == 0 ? "\n\n" + Benchmark.NotTheGame : ""), "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Warning);
            if (b.Kept.Count == 0) return;
            ShowResult(b);
        }

        private void ShowResult(Benchmark b)
        {
            using (BenchmarkDialog d = new BenchmarkDialog(b))
            {
                DialogResult r = d.ShowDialog(this);
                if (d.Picked != null && (r == DialogResult.Yes || r == DialogResult.Retry)) Apply(b, d.Picked, r == DialogResult.Retry);
            }
        }

        /// Met un réglage testé dans le lanceur, avec la résolution où il a été mesuré.
        /// `edit` : le joueur veut partir de ce réglage pour le changer.
        private void Apply(Benchmark b, BenchmarkRun run, bool edit)
        {
            run.Step.Into(_cfg);
            _cfg.Resolution = b.Plan.Choice;
            if (_hasNative) _cfg.Mode = run.Step.Native ? "native" : "classic";
            _cfg.Save(_cfgPath);
            _loading = true;
            LoadIntoUi();
            _loading = false;
            RefreshState();
            _lblStatus.Text = edit
                ? string.Format(L.T("{0} : change ce que tu veux dans les réglages, puis JOUER.", "{0}: change what you like in the settings, then PLAY."), run.Step.Name)
                : L.T("Réglages appliqués : ", "Settings applied: ") + run.Step.Name;
            if (edit) { Activate(); _cbScale.Focus(); }
        }

        // ---------------- Compilation des shaders ----------------
        // Même principe qu'AMER : le jeu est lancé avec LARP_PRELOAD=1, sa fenêtre
        // est cachée, il fabrique les pipelines des parties précédentes (et ceux
        // fournis avec le lanceur), les écrit sur le disque et se ferme tout seul.

        private string PipelineDir { get { return Path.Combine(_root, @"cache\pipelines"); } }

        // L'état vient des fichiers du jeu lui-même : les listes des pipelines demandés
        // pendant les parties (drawn/quad-pipelines.txt) et le manifeste de ceux déjà
        // compilés pour ce build (warm-manifest-v1.bin, écrit aussi en jouant).
        // Une partie des pipelines listés n'est jamais compilée d'avance (environ 4 %) :
        // 96 % des listes, c'est un cache complet. Le pourcentage affiché est rapporté à ça.
        private const int ReachablePercent = 96;
        private const int ReadyPercent = 95;
        private string _coverageKey;
        private int _coverage = -1;

        /// Part (0 à 100) des pipelines compilables qui sont déjà compilés ; -1 sans cache.
        private int ShaderCoverage()
        {
            try
            {
                string dir = PipelineDir;
                string[] lists = { Path.Combine(dir, "drawn-pipelines.txt"), Path.Combine(dir, "quad-pipelines.txt") };
                string manifest = null;
                DateTime newest = DateTime.MinValue;
                if (Directory.Exists(dir))
                    foreach (string blobs in Directory.EnumerateDirectories(dir, "blobs-*"))
                    {
                        string mf = Path.Combine(blobs, "warm-manifest-v1.bin");
                        if (File.Exists(mf) && File.GetLastWriteTimeUtc(mf) > newest) { newest = File.GetLastWriteTimeUtc(mf); manifest = mf; }
                    }
                if (manifest == null) return -1;

                // Relu seulement si un des fichiers a changé (le manifeste fait quelques Mo).
                string key = manifest + "|" + newest.Ticks;
                foreach (string l in lists) key += "|" + (File.Exists(l) ? File.GetLastWriteTimeUtc(l).Ticks : 0);
                if (key == _coverageKey) return _coverage;

                byte[] bytes = File.ReadAllBytes(manifest);
                HashSet<string> made = new HashSet<string>(StringComparer.Ordinal);
                StringBuilder hex = new StringBuilder(32);
                for (int i = 40; i + 32 <= bytes.Length; i += 32)
                {
                    hex.Clear();
                    for (int j = 0; j < 16; j++) hex.Append(bytes[i + j].ToString("x2", CultureInfo.InvariantCulture));
                    made.Add(hex.ToString());
                }
                int wanted = 0, have = 0;
                HashSet<string> seen = new HashSet<string>(StringComparer.Ordinal);
                foreach (string l in lists)
                {
                    if (!File.Exists(l)) continue;
                    foreach (string raw in File.ReadAllLines(l, Encoding.UTF8))
                    {
                        string t = raw.Trim().ToLowerInvariant();
                        if (t.Length != 32 || !seen.Add(t)) continue;
                        wanted++;
                        if (made.Contains(t)) have++;
                    }
                }
                _coverage = wanted == 0 ? -1 : (int)Math.Min(100L, have * 10000L / ((long)wanted * ReachablePercent));
                _coverageKey = key;
                return _coverage;
            }
            catch { return -1; }
        }

        private bool HasWarmCache() { return IsReady(ShaderCoverage()); }

        private string CompiledMark { get { return Path.Combine(PipelineDir, "amertune-compiled.txt"); } }

        private bool IsReady(int cov)
        {
            if (PackChanged()) return false;
            if (cov >= ReadyPercent) return true;
            // Une compilation lancée par le lanceur est allée au bout avec ce pack et
            // cette génération de shaders : c'est prêt, quel que soit le pourcentage.
            // Sur certaines cartes (AMD), une partie des pipelines compilés n'entre
            // jamais dans le manifeste lu ici, et le pourcentage restait bas à tort.
            try { return File.Exists(CompiledMark); }
            catch { return false; }
        }

        // Pack de shaders (bin\shader-replace) : une empreinte de ses fichiers est notée
        // à chaque compilation allée au bout. Si le pack change (mise à jour, pack
        // remplacé à la main), les shaders qu'il remplace sont à recompiler.
        private string PackStampPath { get { return Path.Combine(PipelineDir, "amertune-pack.stamp"); } }
        private string _packStamp, _packKey;

        // Génération des shaders : à augmenter à chaque version dont la traduction des
        // shaders change sans que le pack change (nouveau traducteur, correctif de shader).
        // Elle entre dans l'empreinte, donc le lanceur redemande la compilation tout seul.
        // 2 = traducteur d'AMER 6.0 (lampes lointaines, ombres des phares).
        private const string ShaderGeneration = "2";

        /// Génération des shaders, puis nom, taille et date de chaque fichier du pack,
        /// sous-dossiers compris, hachés.
        private string PackStamp()
        {
            return "g" + ShaderGeneration + "|" + PackFilesStamp();
        }

        private string PackFilesStamp()
        {
            string dir = Path.Combine(_root, @"bin\shader-replace");
            try
            {
                if (!Directory.Exists(dir)) return "none";
                string[] files = Directory.GetFiles(dir, "*", SearchOption.AllDirectories);
                Array.Sort(files, StringComparer.OrdinalIgnoreCase);
                StringBuilder sb = new StringBuilder();
                foreach (string f in files)
                {
                    FileInfo fi = new FileInfo(f);
                    sb.Append(f.Substring(dir.Length)).Append('|').Append(fi.Length).Append('|').Append(fi.LastWriteTimeUtc.Ticks).Append(';');
                }
                string key = sb.ToString();
                if (key == _packKey) return _packStamp;
                using (SHA256 sha = SHA256.Create())
                    _packStamp = files.Length.ToString(CultureInfo.InvariantCulture) + ":" + BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(key))).Replace("-", "");
                _packKey = key;
                return _packStamp;
            }
            catch { return "err"; }
        }

        /// Le pack n'est plus celui de la dernière compilation. Sans empreinte encore
        /// notée (lanceur plus ancien), le pack présent est pris comme référence.
        private bool PackChanged()
        {
            try
            {
                string cur = PackStamp();
                if (!File.Exists(PackStampPath))
                {
                    if (File.Exists(Path.Combine(PipelineDir, "created-pipelines.bin"))) SavePackStamp();
                    return false;
                }
                return File.ReadAllText(PackStampPath, Encoding.UTF8).Trim() != cur;
            }
            catch { return false; }
        }

        private void SavePackStamp()
        {
            try
            {
                Directory.CreateDirectory(PipelineDir);
                File.WriteAllText(PackStampPath, PackStamp(), new UTF8Encoding(false));
            }
            catch { }
        }

        // Le jeu ne demande une partie de ses shaders (environ un quart) qu'au premier
        // chargement en partie : la compilation du lanceur ne peut pas les connaître. Le
        // benchmark charge donc sa partie une fois sans mesurer, à refaire après une
        // compilation, un autre pack ou un autre pilote.
        private string SceneMarkPath { get { return Path.Combine(PipelineDir, "amertune-benchmark.stamp"); } }

        private string SceneMark()
        {
            string compiled = "";
            try { if (File.Exists(CompiledMark)) compiled = File.ReadAllText(CompiledMark, Encoding.UTF8).Trim(); } catch { }
            return PackStamp() + "|" + Gpu.Name + "|" + Requirements.DriverValue("DriverVersion") + "|" + compiled;
        }

        private bool SceneLoaded()
        {
            try { return File.Exists(SceneMarkPath) && File.ReadAllText(SceneMarkPath, Encoding.UTF8).Trim() == SceneMark(); }
            catch { return false; }
        }

        private void SaveSceneMark()
        {
            try
            {
                Directory.CreateDirectory(PipelineDir);
                File.WriteAllText(SceneMarkPath, SceneMark(), new UTF8Encoding(false));
            }
            catch { }
        }

        /// Écrit quand une compilation lancée par le lanceur est allée jusqu'au bout.
        private void SaveCompiledMark()
        {
            try
            {
                Directory.CreateDirectory(PipelineDir);
                File.WriteAllText(CompiledMark, DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss", CultureInfo.InvariantCulture) + Environment.NewLine, new UTF8Encoding(false));
            }
            catch { }
        }

        /// Cartes AMD, une seule fois : les shaders compilés avant le garde-fou du compilateur
        /// (amertune 1.1.0) font planter amdxc64. On efface les shaders compilés, mais on garde
        /// les listes des pipelines demandés : la compilation suivante refait tout. Rien ne
        /// change sur NVIDIA et Intel, où le cache reste.
        private void ResetAmdCacheOnce()
        {
            if (!Gpu.IsAmd) return;
            string cache = Path.Combine(_root, "cache");
            string flag = Path.Combine(cache, "amd-cache-reset-1.1.0.flag");
            if (File.Exists(flag)) return;
            SetBusy(true, L.T("Carte AMD : effacement de l'ancien cache de shaders (une seule fois)…", "AMD card: clearing the old shader cache (once only)…"));
            _progress.Style = ProgressBarStyle.Marquee;
            Thread t = new Thread(() =>
            {
                try
                {
                    string pipes = Path.Combine(cache, "pipelines");
                    if (Directory.Exists(pipes))
                    {
                        foreach (string d in Directory.GetDirectories(pipes, "blobs-*")) { try { Directory.Delete(d, true); } catch { } }
                        foreach (string f in new[] { "created-pipelines.bin", "created-shaders.bin", "amertune-compiled.txt" })
                            try { File.Delete(Path.Combine(pipes, f)); } catch { }
                    }
                    string shaders = Path.Combine(cache, "shaders");
                    if (Directory.Exists(shaders)) { try { Directory.Delete(shaders, true); } catch { } }
                    Directory.CreateDirectory(cache);
                    File.WriteAllText(flag, DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss", CultureInfo.InvariantCulture) + Environment.NewLine, new UTF8Encoding(false));
                }
                catch { }
                try
                {
                    BeginInvoke((Action)(() =>
                    {
                        _progress.Style = ProgressBarStyle.Blocks;
                        SetBusy(false, L.T("Ancien cache AMD effacé : compile les shaders avant de jouer.", "Old AMD cache cleared: compile the shaders before playing."));
                        _coverageKey = null;
                        RefreshState();
                    }));
                }
                catch { }
            });
            t.IsBackground = true;
            t.Start();
        }

        /// Ajoute aux listes du cache les pipelines fournis avec le lanceur (repris d'AMER),
        /// pour qu'une première installation ait déjà de quoi compiler.
        private void SeedPipelineLists()
        {
            PipelineList.Merge(PipelineDir, Benchmark.GameRunning);
            MergeSeeds();
        }

        /// À l'ouverture du lanceur. Les listes des pipelines dessinés ne grandissent que chez qui a déjà
        /// compilé par le lanceur : sans cette marque, le pourcentage baisserait et il redemanderait de compiler.
        private void AddKnownPipelines()
        {
            PipelineList.Merge(PipelineDir, Benchmark.GameRunning);
            if (File.Exists(CompiledMark) && !Benchmark.GameRunning()) MergeSeeds();
        }

        private readonly object _seeds = new object();

        private void MergeSeeds()
        {
            lock (_seeds)
            {
                MergeSeed(Path.Combine(PipelineDir, "drawn-pipelines.txt"), "amer_seed_drawn.txt.gz", 8192);
                MergeSeed(Path.Combine(PipelineDir, "quad-pipelines.txt"), "amer_seed_quad.txt.gz", 4096);
            }
        }

        private static void MergeSeed(string target, string resource, int max)
        {
            try
            {
                HashSet<string> seen = new HashSet<string>(StringComparer.Ordinal);
                List<string> merged = new List<string>();
                if (File.Exists(target))
                    foreach (string raw in File.ReadAllLines(target, Encoding.UTF8))
                    {
                        string t = raw.Trim();
                        if (t.Length > 0 && seen.Add(t)) merged.Add(t);
                    }
                int before = merged.Count;
                using (Stream rs = Assembly.GetExecutingAssembly().GetManifestResourceStream(resource))
                {
                    if (rs == null) return;
                    using (GZipStream gz = new GZipStream(rs, CompressionMode.Decompress))
                    using (StreamReader r = new StreamReader(gz, Encoding.UTF8))
                    {
                        string line;
                        while (merged.Count < max && (line = r.ReadLine()) != null)
                        {
                            string t = line.Trim();
                            if (t.Length == 32 && seen.Add(t)) merged.Add(t);
                        }
                    }
                }
                if (merged.Count > before)
                {
                    Directory.CreateDirectory(Path.GetDirectoryName(target));
                    File.WriteAllLines(target, merged, new UTF8Encoding(false));
                }
            }
            catch { }
        }

        private void CompileShaders(bool playAfter, bool benchAfter = false)
        {
            if (_preload != null || !HardDiskAccepted()) return;
            PlaceShaders();
            Prepare((exe, game, generator) => { _benchAfterPreload = benchAfter; StartPreload(exe, game, generator, playAfter); });
        }

        private bool _hardDiskSaid;

        /// Une fois par ouverture du lanceur : sur un disque dur, compiler prend bien plus longtemps.
        private bool HardDiskAccepted()
        {
            if (_hardDiskSaid || !Disk.IsHard(_root)) return true;
            if (NeonMessage.Show(this, Disk.Advice(_root) + "\n\n" +
                L.T("Sur un disque dur, la compilation des shaders et les chargements sont bien plus longs, et peuvent sembler bloqués.\n\nCompiler ici quand même ?",
                    "On a hard disk, compiling the shaders and loading take much longer, and may look stuck.\n\nCompile here anyway?"),
                "Amertune", MessageBoxButtons.YesNo, MessageBoxIcon.Warning) != DialogResult.Yes) return false;
            _hardDiskSaid = true;
            return true;
        }

        private static readonly Regex RxQueued = new Regex(@"earlier runs are queued.*?\bqueued=(\d+)", RegexOptions.Compiled);
        private static readonly Regex RxBeingMade = new Regex(@"\((\d+) being made\)", RegexOptions.Compiled);

        private void StartPreload(string exe, string game, string generator, bool playAfter)
        {
            Dictionary<string, string> env;
            List<string> args;
            BuildCommand(exe, game, generator, out env, out args);
            SeedPipelineLists();

            env["LARP_PRELOAD"] = "1";
            env["LARP_CORES"] = "free";
            env["LARP_PIPELINE_HOLD_PRIORITY"] = "normal";
            // Fils de compilation selon la mémoire, comme AMER.
            MEMORYSTATUSEX ms = new MEMORYSTATUSEX { dwLength = (uint)Marshal.SizeOf(typeof(MEMORYSTATUSEX)) };
            int threads = 8;
            if (GlobalMemoryStatusEx(ref ms))
            {
                long ramGb = (long)(ms.ullTotalPhys >> 30), commitGb = (long)(ms.ullAvailPageFile >> 30);
                double freeGb = ms.ullAvailPhys / (1024.0 * 1024.0 * 1024.0);
                threads = ramGb <= 12 ? ((commitGb >= 14 && freeGb >= 6.0) ? 6 : 4)
                    : (ramGb <= 16 ? ((commitGb >= 12 && freeGb >= 6.5) ? 12 : 8) : 16);
            }
            env["LARP_PRELOAD_THREADS"] = Math.Max(2, Math.Min(threads, Environment.ProcessorCount - 2)).ToString(CultureInfo.InvariantCulture);

            string logDir = Path.Combine(_root, "logs");
            Directory.CreateDirectory(logDir);
            string log = Path.Combine(logDir, "preload.log");
            ProcessStartInfo psi = new ProcessStartInfo
            {
                FileName = exe, Arguments = string.Join(" ", args), WorkingDirectory = _root,
                UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true
            };
            List<string> stale = new List<string>();
            foreach (string k in psi.EnvironmentVariables.Keys)
                if (k.StartsWith("LARP_", StringComparison.OrdinalIgnoreCase) || k.Equals("MIMALLOC_PURGE_DELAY", StringComparison.OrdinalIgnoreCase)) stale.Add(k);
            foreach (string k in stale) psi.EnvironmentVariables.Remove(k);
            foreach (var kv in env) psi.EnvironmentVariables[kv.Key] = kv.Value;

            _preloadTotal = 0;
            _playAfterPreload = playAfter;
            _preloadStopped = false;
            _preloadDone = false;
            try
            {
                lock (_preloadLock) _preloadLog = new StreamWriter(log, false, new UTF8Encoding(false)) { AutoFlush = true };
                Process p = new Process { StartInfo = psi, EnableRaisingEvents = true };
                p.OutputDataReceived += OnPreloadOutput;
                p.ErrorDataReceived += OnPreloadOutput;
                p.Exited += (s, e) => { try { BeginInvoke((Action)(() => PreloadEnded(exe, game, generator, log))); } catch { } };
                p.Start();
                p.BeginOutputReadLine();
                p.BeginErrorReadLine();
                _preload = p;
            }
            catch (Exception ex)
            {
                ClosePreloadLog();
                NeonMessage.Show(this, L.T("Lancement impossible :\n", "Launch failed:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
                return;
            }

            _btnPlay.Enabled = false;
            _btnShortcut.Enabled = false;
            _btnBench.Enabled = false;
            _btnShaders.Enabled = true;
            ShowMode();
            _btnShaders.Text = L.T("Arrêter la compilation", "Stop compiling");
            _progress.Visible = true;
            _progress.Style = ProgressBarStyle.Marquee;
            _lblShaders.ForeColor = Theme.Ink;
            _lblShaders.Text = L.T("Préparation…", "Preparing…");
            _lblStatus.Text = L.T("Compilation des shaders en arrière-plan : le jeu reste caché et se fermera tout seul.", "Compiling shaders in the background: the game stays hidden and closes by itself.");

            // Cache la fenêtre du jeu dès qu'elle apparaît.
            _hideTimer = new System.Windows.Forms.Timer { Interval = 100 };
            _hideTimer.Tick += (s, e) =>
            {
                try { if (_preload != null && !_preload.HasExited) HideWindowsOf(_preload.Id); } catch { }
            };
            _hideTimer.Start();
        }

        private void OnPreloadOutput(object sender, DataReceivedEventArgs e)
        {
            if (e.Data == null) return;
            string line = e.Data;
            lock (_preloadLock) { if (_preloadLog != null) { try { _preloadLog.WriteLine(line); } catch { } } }
            if (line.IndexOf("preload done, leaving", StringComparison.Ordinal) >= 0) _preloadDone = true;
            long n;
            Match q = RxQueued.Match(line);
            Match b = RxBeingMade.Match(line);
            if (!q.Success && !b.Success) return;
            try
            {
                BeginInvoke((Action)(() =>
                {
                    if (q.Success && long.TryParse(q.Groups[1].Value, out n) && n > 0) _preloadTotal = n;
                    if (b.Success && long.TryParse(b.Groups[1].Value, out n))
                    {
                        if (n > _preloadTotal) _preloadTotal = n;
                        if (_preloadTotal > 0 && _preload != null)
                        {
                            long done = Math.Max(0, _preloadTotal - n);
                            int pct = (int)Math.Max(0, Math.Min(100, done * 100L / _preloadTotal));
                            _progress.Style = ProgressBarStyle.Continuous;
                            _progress.Value = pct;
                            _lblShaders.Text = string.Format(CultureInfo.CurrentCulture, "{0:N0} / {1:N0} ({2} %)", done, _preloadTotal, pct);
                        }
                    }
                }));
            }
            catch { }
        }

        private void PreloadEnded(string exe, string game, string generator, string log)
        {
            int code = -1;
            try { if (_preload != null) { _preload.WaitForExit(); code = _preload.ExitCode; } } catch { }
            if (_hideTimer != null) { _hideTimer.Stop(); _hideTimer.Dispose(); _hideTimer = null; }
            try { if (_preload != null) _preload.Dispose(); } catch { }
            _preload = null;
            ClosePreloadLog();
            try { File.Copy(log, Path.Combine(_root, @"logs\preload-" + DateTime.Now.ToString("yyyyMMdd-HHmmss", CultureInfo.InvariantCulture) + ".log"), true); } catch { }
            if (IsDisposed) return;

            _progress.Style = ProgressBarStyle.Blocks;
            SetBusy(false, "");
            bool ok = (code == 0 || _preloadDone) && !_preloadStopped;
            if (ok) { SaveCompiledMark(); SavePackStamp(); }
            RefreshState();
            if (ok)
            {
                _lblStatus.Text = L.T("Shaders compilés.", "Shaders compiled.");
                bool bench = _benchAfterPreload;
                _benchAfterPreload = false;
                if (_playAfterPreload) { _playAfterPreload = false; Launch(exe, game, generator); }
                else if (bench) StartBenchmark();
            }
            else if (_preloadStopped)
                _lblStatus.Text = L.T("Compilation arrêtée.", "Compiling stopped.");
            else
                NeonMessage.Show(this,
                    string.Format(L.T("La compilation s'est arrêtée (code {0}). Fin du journal :\n\n", "Compiling stopped (code {0}). End of the log:\n\n"), code) + LogTail(log),
                    "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
            _playAfterPreload = _benchAfterPreload = false;
        }

        private void StopPreload()
        {
            Process p = _preload;
            if (p == null) return;
            try
            {
                if (!p.HasExited)
                {
                    // Le jeu et tout ce qu'il a lancé.
                    Process k = Process.Start(new ProcessStartInfo("taskkill", "/T /F /PID " + p.Id.ToString(CultureInfo.InvariantCulture)) { CreateNoWindow = true, UseShellExecute = false });
                    if (k != null) k.WaitForExit(5000);
                }
            }
            catch { try { p.Kill(); } catch { } }
        }

        private void ClosePreloadLog()
        {
            lock (_preloadLock)
            {
                if (_preloadLog == null) return;
                try { _preloadLog.Dispose(); } catch { }
                _preloadLog = null;
            }
        }

        private delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
        [DllImport("user32.dll")] private static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
        [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
        [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr hWnd);
        [DllImport("user32.dll")] private static extern bool ShowWindow(IntPtr hWnd, int cmd);

        private static void HideWindowsOf(int pid)
        {
            EnumWindows((h, l) =>
            {
                uint owner;
                GetWindowThreadProcessId(h, out owner);
                if (owner == (uint)pid && IsWindowVisible(h)) ShowWindow(h, 0);
                return true;
            }, IntPtr.Zero);
        }

        private static string LogTail(string log)
        {
            try
            {
                using (FileStream fs = new FileStream(log, FileMode.Open, FileAccess.Read, FileShare.ReadWrite))
                using (StreamReader r = new StreamReader(fs))
                {
                    string[] lines = r.ReadToEnd().Split(new[] { '\n' });
                    return string.Join("\n", lines.Skip(Math.Max(0, lines.Length - 12)).ToArray()).Trim();
                }
            }
            catch { return log; }
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct MEMORYSTATUSEX
        {
            public uint dwLength, dwMemoryLoad;
            public ulong ullTotalPhys, ullAvailPhys, ullTotalPageFile, ullAvailPageFile, ullTotalVirtual, ullAvailVirtual, ullAvailExtendedVirtual;
        }

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool GlobalMemoryStatusEx(ref MEMORYSTATUSEX m);

        /// Taille du cache de streaming selon la place libre et la mémoire, comme AMER.
        private static int DstorageCapGb(long freeGb)
        {
            MEMORYSTATUSEX ms = new MEMORYSTATUSEX { dwLength = (uint)Marshal.SizeOf(typeof(MEMORYSTATUSEX)) };
            double ramGb = GlobalMemoryStatusEx(ref ms) ? ms.ullTotalPhys / (1024.0 * 1024.0 * 1024.0) : 16.0;
            int diskCap = freeGb >= 22 ? 12 : freeGb >= 14 ? 6 : freeGb >= 10 ? 4 : freeGb >= 6 ? 2 : 0;
            int ramCap = ramGb > 18.0 ? 12 : ramGb > 13.0 ? 6 : ramGb > 10.0 ? 4 : 2;
            return Math.Min(diskCap, ramCap);
        }
    }


    // ------------------------------------------------------------------------
    // Benchmark : le jeu charge la partie de benchmark\partie et rejoue
    // benchmark\sequence.txt (LARP_BENCH=play). Tout se passe dans benchmark\data,
    // refait avant chaque passage : les parties du joueur (data) ne sont jamais lues.
    // ------------------------------------------------------------------------
    static class GpuUse
    {
        /// En dessous, c'est l'affichage normal d'un programme ouvert (la carte au repos
        /// tourne au ralenti, ce qui gonfle ses pourcentages).
        private const double FromPercent = 15;

        /// Les programmes qui occupent la partie 3D de la carte, le plus gourmand d'abord.
        /// Mêmes compteurs que le Gestionnaire des tâches ; vide s'ils sont illisibles.
        public static List<string> Others()
        {
            List<string> names = new List<string>();
            try
            {
                PerformanceCounterCategory engines = new PerformanceCounterCategory("GPU Engine");
                InstanceDataCollection first = engines.ReadCategory()["Utilization Percentage"];
                Thread.Sleep(1500);
                InstanceDataCollection second = engines.ReadCategory()["Utilization Percentage"];
                Dictionary<int, double> use = new Dictionary<int, double>();
                foreach (InstanceData now in second.Values)
                {
                    Match m = Regex.Match(now.InstanceName, @"^pid_(\d+)_.*engtype_3D$", RegexOptions.IgnoreCase);
                    if (!m.Success || !first.Contains(now.InstanceName)) continue;
                    int pid = int.Parse(m.Groups[1].Value, CultureInfo.InvariantCulture);
                    double sum;
                    use.TryGetValue(pid, out sum);
                    use[pid] = sum + CounterSample.Calculate(first[now.InstanceName].Sample, now.Sample);
                }
                foreach (var kv in use.OrderByDescending(x => x.Value))
                {
                    if (kv.Value < FromPercent) break;
                    try
                    {
                        using (Process p = Process.GetProcessById(kv.Key), self = Process.GetCurrentProcess())
                        {
                            string n = p.ProcessName;
                            // dwm : l'affichage de Windows, toujours là.
                            if (p.Id == self.Id || n.Equals("dwm", StringComparison.OrdinalIgnoreCase) || names.Contains(n)) continue;
                            names.Add(n);
                        }
                    }
                    catch (ArgumentException) { }
                }
            }
            catch { }
            return names;
        }
    }

    /// Un passage du benchmark : ce qu'il mesure, et ce qu'il change aux réglages du lanceur.
    sealed class BenchmarkStep
    {
        /// Une valeur absente laisse celle du lanceur.
        public string Name, Key, Console, Upscaler, Scale, FrameGen;
        /// Mesurée dans le mode natif, sinon en classique.
        public bool Native;

        public void Into(Config c)
        {
            if (Console != null) c.Console = Console;
            if (Upscaler != null) c.Upscaler = Upscaler;
            if (Scale != null) c.Scale = Scale;
            if (FrameGen != null) c.FrameGen = FrameGen;
        }
    }

    /// Ce que le joueur a choisi de mesurer.
    sealed class BenchmarkPlan
    {
        public string Title, Resolution;
        /// La résolution telle que le lanceur la garde ("native" comprise).
        public string Choice;
        /// Le nombre de passages, au plus.
        public int Most;
        /// Une étape qui demande tous les fichiers à télécharger ; null : ceux des réglages du lanceur.
        public BenchmarkStep Needs;
        /// L'étape qui suit ces passages ; null quand c'est fini.
        public Func<List<BenchmarkRun>, BenchmarkStep> Next;
        /// Le passage dont les réglages sont conseillés ; null : ce test ne conseille rien.
        public Func<List<BenchmarkRun>, BenchmarkRun> Advice;
        /// Au moins un passage est en classique : ses shaders doivent être prêts.
        public bool UsesClassic = true;

        /// Un passage par version de la console, le reste comme dans le lanceur.
        public static BenchmarkPlan Performance(bool native)
        {
            return Fixed(native ? L.T("Test de performance du natif", "Native performance test") : L.T("Test de performance", "Performance test"), !native, new[]
            {
                new BenchmarkStep { Name = "Series S", Key = Key(native, "series-s"), Console = "series-s", Native = native },
                new BenchmarkStep { Name = "Series X", Key = Key(native, "series-x"), Console = "series-x", Native = native }
            });
        }

        /// Un passage par mode de jeu, avec les réglages du lanceur.
        public static BenchmarkPlan Modes(string console)
        {
            return Fixed(L.T("Classique vs natif", "Classic vs native"), true, new[]
            {
                new BenchmarkStep { Name = L.T("Classique", "Classic"), Key = Key(false, console), Console = console },
                new BenchmarkStep { Name = L.T("Natif", "Native"), Key = Key(true, console), Console = console, Native = true }
            });
        }

        private static string Key(bool native, string key) { return native ? "natif-" + key : key; }

        private static BenchmarkPlan Fixed(string title, bool classic, BenchmarkStep[] steps)
        {
            return new BenchmarkPlan
            {
                Title = title, Most = steps.Length, UsesClassic = classic,
                Next = kept => kept.Count < steps.Length ? steps[kept.Count] : null
            };
        }

        /// Le but : 60 images affichées par seconde, frame gen comprise (à 5 % près, l'écart
        /// normal entre deux mesures), et « Smooth » comme le dit le compteur F12 : en moyenne
        /// moins de 1 ms entre la durée d'une image affichée et celle d'avant.
        public const double Goal = 60, Near = 0.95 * Goal, SmoothMs = 1;
        /// Les images réelles qu'il faut à la frame gen x2 pour y arriver.
        public const double Half = Goal / 2;
        /// Et à la x3, qui montre 60 images avec 20 réelles.
        public const double Third = Goal / 3;
        /// Le natif est gardé s'il ne coûte pas plus que ça, en %.
        public const double MostLost = 20;

        /// En Series S, avec DLSS sur NVIDIA et FSR ailleurs. Part d'ultra qualité sans frame gen, puis :
        /// - moins de 20 images réelles : performance sans frame gen, gardé s'il en donne 20,
        ///   sinon ultra performance sans frame gen ; puis frame gen x2 et x3 ;
        /// - moins de 30 : qualité, frame gen x2 puis x3, et performance x3 si le but n'est pas atteint ;
        /// - sinon : natif s'il tient (ultra qualité sinon), frame gen x2 puis x3.
        /// S'arrête dès que le but est atteint : à qualité égale, x2 vaut mieux que x3.
        /// Conseille la plus belle image parmi les réglages qui atteignent le but, sinon le plus proche.
        public static BenchmarkPlan Advisor(string upscaler, bool native)
        {
            Func<BenchmarkStep, BenchmarkStep> of = step =>
            {
                if (step != null && native) { step.Native = true; step.Key = Key(true, step.Key); }
                return step;
            };
            return new BenchmarkPlan
            {
                Title = native ? L.T("Conseiller en performances du natif", "Native performance advisor") : L.T("Conseiller en performances", "Performance advisor"), Most = 5, UsesClassic = !native,
                Needs = Preset(upscaler, "0.77", "3x"),
                Next = kept => { BenchmarkRun best; return of(Walk(upscaler, kept, out best)); },
                Advice = kept => { BenchmarkRun best; return Walk(upscaler, kept, out best) == null ? best : null; }
            };
        }

        /// L'étape qui suit, ou null et le passage conseillé.
        private static BenchmarkStep Walk(string upscaler, List<BenchmarkRun> kept, out BenchmarkRun best)
        {
            best = null;
            if (kept.Count == 0) return Preset(upscaler, "0.77", "off");
            BenchmarkRun plain = kept[0];
            int i = 1;
            string scale = "0.667";
            if (plain.Fps < Third)
            {
                if (kept.Count == 1) return Preset(upscaler, "0.50", "off");
                scale = "0.50";
                i = 2;
                if (kept[1].Fps < Third)
                {
                    if (kept.Count == 2) return Preset(upscaler, "0.333", "off");
                    scale = "0.333";
                    i = 3;
                }
            }
            else if (plain.Fps >= Half)
            {
                if (kept.Count == 1) return Preset(upscaler, "1.00", "off");
                if (kept[1].ReachesGoal || 100 * (plain.Fps - kept[1].Fps) / plain.Fps <= MostLost) plain = kept[1];
                scale = plain.Step.Scale;
                i = 2;
            }
            if (!kept.Any(r => r.ReachesGoal && Image(r.Step.Scale) >= Image(scale)) && kept.Count < i + 2)
                return Preset(upscaler, scale, kept.Count == i ? "2x" : "3x");
            // Une première passe tout près de 20 peut tomber ici ou dans la branche d'en dessous.
            if (scale == "0.667" && kept.Count == i + 2 && !kept.Any(r => r.ReachesGoal)) return Preset(upscaler, "0.50", "3x");
            best = kept.Where(r => r.ReachesGoal).OrderByDescending(r => Image(r.Step.Scale)).ThenBy(r => r.ShownEach).FirstOrDefault()
                ?? kept.OrderByDescending(r => Math.Min(r.Shown, Near)).ThenBy(r => r.Jitter).First();
            return null;
        }

        private static double Image(string scale) { return double.Parse(scale, CultureInfo.InvariantCulture); }

        private static BenchmarkStep Preset(string upscaler, string scale, string fg)
        {
            string quality = scale == "1.00" ? L.T("natif", "native") : scale == "0.77" ? L.T("ultra qualité", "ultra quality") : scale == "0.333" ? L.T("ultra performance", "ultra performance") : scale == "0.50" ? L.T("performance", "performance") : L.T("qualité", "quality");
            return new BenchmarkStep
            {
                Name = upscaler.ToUpperInvariant() + " " + quality + ", " + (fg == "off" ? L.T("sans frame gen", "no frame gen") : "frame gen x" + fg.TrimEnd('x')),
                Key = upscaler + "-" + scale + "-" + fg, Console = "series-s", Upscaler = upscaler, Scale = scale, FrameGen = fg
            };
        }
    }

    sealed class BenchmarkRun
    {
        public BenchmarkStep Step;
        public double Fps, Low, Worst;
        /// Fréquence moyenne et température la plus haute de la carte ; 0 si son pilote ne les donne pas.
        public double Clock, Hottest;
        public int Compiled, Waits, ShownEach;
        public bool Interrupted;

        /// Les images affichées par seconde, frame gen comprise.
        public double Shown { get { return Fps * ShownEach; } }
        /// L'écart moyen entre la durée d'une image affichée et celle d'avant, en ms ; 0 si l'exe ne le donne pas.
        public double Jitter;
        public bool Smooth { get { return Jitter < BenchmarkPlan.SmoothMs; } }
        public bool ReachesGoal { get { return Shown >= BenchmarkPlan.Near && Smooth; } }

        public string Card { get { return Clock > 0 ? string.Format(CultureInfo.CurrentCulture, "{0:0} MHz, {1:0} °C", Clock, Hottest) : "-"; } }

        /// Un passage où le jeu s'est figé, a compilé, a attendu ses shaders ou a été interrompu ne dit rien des réglages.
        /// Le jeu a encore préparé des shaders, sans être interrompu.
        public bool Shaders { get { return !Interrupted && (Compiled > 0 || Waits > 0); } }
        public bool Disturbed { get { return Interrupted || Compiled > 0 || Waits > 0 || Worst >= Benchmark.FreezeMs; } }

        /// La dernière ligne de resultats.csv, d'après les noms de sa première ligne ; null s'il n'y en a pas.
        public static BenchmarkRun Read(string csv, int already)
        {
            if (!File.Exists(csv)) return null;
            string[] lines = File.ReadAllLines(csv, Encoding.UTF8).Where(l => l.Trim().Length > 0).ToArray();
            if (lines.Length < 2 + already) return null;
            string[] head = lines[0].Split(';'), v = lines[lines.Length - 1].Split(';');
            if (v.Length != head.Length) return null;
            Func<string, string> of = name => { int i = Array.IndexOf(head, name); return i < 0 ? "" : v[i]; };
            BenchmarkRun r = new BenchmarkRun();
            int compiled, waits, shown;
            if (!Number(of("images_s"), out r.Fps) || !Number(of("bas_1pct"), out r.Low) || !Number(of("pire_ms"), out r.Worst) || r.Fps <= 0) return null;
            if (int.TryParse(of("pipelines_compiles"), out compiled)) r.Compiled = compiled;
            if (int.TryParse(of("attentes_shaders"), out waits)) r.Waits = waits;
            r.ShownEach = int.TryParse(of("affichees_par_image"), out shown) ? shown : 1;
            if (!Number(of("horloge_mhz"), out r.Clock) || !Number(of("temperature_max"), out r.Hottest)) r.Clock = r.Hottest = 0;
            if (!Number(of("irregularite_ms"), out r.Jitter)) r.Jitter = 0;
            r.Interrupted = of("interrompu") == "oui";
            return r;
        }

        private static bool Number(string text, out double value)
        {
            return double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out value);
        }
    }

    sealed class Benchmark
    {
        public const int Retries = 2;
        public const double FreezeMs = 500;
        /// Un passage dure 3 à 4 minutes : au-delà de celle-ci, le jeu est bloqué. Large, pour un disque lent.
        public const int MostMinutes = 15;
        /// La préparation attend tous les shaders, même s'ils n'ont pas été compilés avant.
        public const int MostPreparing = 60;

        /// Ce que le launcher affiche ; la fin, avec un message si tout n'a pas été fait.
        public event Action<string> Progress;
        public event Action<string> Ended;
        /// Charger d'abord la partie du benchmark une fois, sans rien mesurer ; et c'est fait.
        public bool Prepare;
        public event Action Prepared;
        /// Les passages retenus, un par étape du plan et dans l'ordre, et ceux refaits.
        public readonly List<BenchmarkRun> Kept = new List<BenchmarkRun>();
        public int Redone;

        [DllImport("user32.dll")]
        private static extern bool AllowSetForegroundWindow(int pid);

        public readonly BenchmarkPlan Plan;
        private readonly string _root, _dir, _data, _results, _exe;
        private string Exe { get { return _step.Native ? Native.Program(_root) : _exe; } }
        /// Ce dont les derniers shaders sont prêts : une version de la console, dans un mode.
        private string Loaded { get { return (_step.Native ? "natif-" : "") + _step.Console; } }
        private readonly Func<BenchmarkStep, KeyValuePair<Dictionary<string, string>, List<string>>> _build;
        private Dictionary<string, string> _env;
        private List<string> _args;
        private BenchmarkStep _step;
        private Process _shell;
        private System.Windows.Forms.Timer _timer;
        private int _lines;
        private int _launches;
        private bool _stopped, _over, _late, _preparing;
        /// Les versions de la console dont la partie a déjà été chargée ici.
        private readonly HashSet<string> _loaded = new HashSet<string>();
        private string _note = "";
        private int Most { get { return _preparing ? MostPreparing : MostMinutes; } }
        private string Preparing { get { return Path.Combine(_results, "preparation"); } }
        private readonly Stopwatch _since = new Stopwatch();

        /// `build` donne les variables et les arguments de lancement d'une étape.
        public Benchmark(string root, string exe, BenchmarkPlan plan, Func<BenchmarkStep, KeyValuePair<Dictionary<string, string>, List<string>>> build)
        {
            Plan = plan;
            _root = root;
            _dir = Path.Combine(root, "benchmark");
            _data = Path.Combine(_dir, "data");
            _results = Path.Combine(_dir, @"resultats\" + DateTime.Now.ToString("yyyy-MM-dd_HHmmss", CultureInfo.InvariantCulture));
            _exe = exe;
            _build = build;
        }

        /// Les réglages de l'étape, et ce que tous les passages ont en commun.
        private void Set(BenchmarkStep step)
        {
            var built = _build(step);
            _step = step;
            _env = new Dictionary<string, string>(built.Key, StringComparer.OrdinalIgnoreCase);
            _args = new List<string>(built.Value);
            // (amertune-env.ini passe après les réglages : il ne doit pas changer ce qui est mesuré.)
            _args[_args.IndexOf("--console") + 1] = step.Console;
            _env["LARP_RESOLUTION"] = Plan.Resolution;
            if (step.Upscaler != null) _env["LARP_UPSCALER"] = step.Upscaler;
            if (step.Scale != null) _env["LARP_UPSCALER_SCALE"] = step.Scale;
            if (step.FrameGen != null) _env["LARP_FRAME_GENERATION"] = step.FrameGen;
            _env["LARP_BENCH"] = "play";
            _env["LARP_BENCH_SEQUENCE"] = Path.Combine(_dir, "sequence.txt");
            _env["LARP_BENCH_RESULTS"] = _results;
            _env["LARP_BENCH_LABEL"] = step.Key;
            _env["LARP_DATA_DIR"] = _data;
            _env["LARP_PROFILES"] = "0";
            _env["LARP_RADIO"] = "0";
            _env["LARP_DISCORD"] = "0";
            _env["LARP_CONTROLS"] = "pad";
            // Le détail dynamique ramène toujours vers les mêmes images par seconde : il cacherait les écarts.
            _env.Remove("LARP_DYN_LOD");
            if (step.Native) _env["LARP_LOG_FILE"] = Path.Combine(_root, @"logs\benchmark-natif-jeu.log"); // celui de la partie reste
        }

        /// Un joueur a pris le test pour le jeu, et joué dans sa partie.
        public static string NotTheGame
        {
            get
            {
                return L.T("Ce test ne lance pas ta partie. Pour jouer : le raccourci Amertune, ou « Jouer » dans le launcher.",
                    "This test does not start your own game. To play: the Amertune shortcut, or \"Play\" in the launcher.");
            }
        }

        public static bool Available(string root)
        {
            return Directory.Exists(Path.Combine(root, @"benchmark\partie")) && File.Exists(Path.Combine(root, @"benchmark\sequence.txt"));
        }

        /// Une partie, classique ou native. (Préparer le natif n'en est pas une.)
        public static bool GameRunning()
        {
            bool preparing = NativeSetup.Going(LauncherForm.FindRoot());
            foreach (Process p in Process.GetProcesses())
            {
                try
                {
                    string n = p.ProcessName;
                    if (n.Equals("larp", StringComparison.OrdinalIgnoreCase) || n.StartsWith("larp-", StringComparison.OrdinalIgnoreCase) || Native.IsGame(p, preparing)) return true;
                }
                catch { }
                finally { p.Dispose(); }
            }
            return false;
        }

        public void Start()
        {
            _timer = new System.Windows.Forms.Timer { Interval = 500 };
            _timer.Tick += (s, e) => Tick();
            _preparing = Prepare;
            try { Set(Plan.Next(Kept)); Launch(); }
            catch (Exception ex) { End(L.T("Benchmark impossible :\n", "The benchmark could not run:\n") + ex.Message); }
        }

        /// Arrêt demandé : ferme le jeu lancé ici, et lui seul.
        public void Stop()
        {
            _stopped = true;
            Kill();
        }

        private void Kill()
        {
            Process p = _shell;
            if (p == null) return;
            try
            {
                if (p.HasExited) return;
                using (Process k = Process.Start(new ProcessStartInfo("taskkill", "/T /F /PID " + p.Id.ToString(CultureInfo.InvariantCulture)) { CreateNoWindow = true, UseShellExecute = false }))
                    if (k != null) k.WaitForExit(5000);
            }
            catch { }
        }

        private void Launch()
        {
            Directory.CreateDirectory(_preparing ? Preparing : _results);
            Directory.CreateDirectory(Path.Combine(_root, "logs"));
            Fresh();
            int n = Kept.Count + 1, redo = Redone;
            string log = Path.Combine(_root, @"logs\benchmark-" + (_preparing ? "preparation" : (++_launches).ToString(CultureInfo.InvariantCulture)) + ".log");
            ProcessStartInfo psi = new ProcessStartInfo
            {
                FileName = "cmd.exe",
                Arguments = string.Format("/c \"\"{0}\" {1} > \"{2}\" 2>&1\"", Exe, string.Join(" ", _args), log),
                WorkingDirectory = _root, UseShellExecute = false, CreateNoWindow = true
            };
            foreach (string k in psi.EnvironmentVariables.Keys.Cast<string>().ToArray())
                if (k.StartsWith("LARP_", StringComparison.OrdinalIgnoreCase) || k.StartsWith("TEQUILA_", StringComparison.OrdinalIgnoreCase) || k.Equals("MIMALLOC_PURGE_DELAY", StringComparison.OrdinalIgnoreCase)) psi.EnvironmentVariables.Remove(k);
            foreach (var kv in _env) psi.EnvironmentVariables[kv.Key] = kv.Value;
            if (_preparing) { psi.EnvironmentVariables["LARP_BENCH_RESULTS"] = Preparing; psi.EnvironmentVariables["LARP_BENCH_LABEL"] = "preparation"; }
            // Le jeu se met devant lui-même : Windows ne le permet que si le lanceur l'autorise.
            try { AllowSetForegroundWindow(-1); } catch { }
            _shell = Process.Start(psi);
            _late = false;
            _since.Restart();
            if (Progress != null && _preparing)
                Progress(L.T("Préparation des derniers shaders, la mesure commence ensuite. Commandes bloquées, le jeu se ferme tout seul.", "Preparing the last shaders, measuring starts right after. Controls locked, the game closes by itself."));
            else if (Progress != null)
                Progress(_note + string.Format((Plan.Advice != null ? L.T("Passage {0} ({1} au plus) : {3}{2}. Commandes bloquées, le jeu se ferme tout seul.", "Run {0} ({1} at most): {3}{2}. Controls locked, the game closes by itself.") : L.T("Passage {0} sur {1} : {3}{2}. Commandes bloquées, le jeu se ferme tout seul.", "Run {0} of {1}: {3}{2}. Controls locked, the game closes by itself.")), n, Plan.Most,
                    redo > 0 ? string.Format(redo > 1 ? L.T(" ({0} refaits)", " ({0} done again)") : L.T(" ({0} refait)", " ({0} done again)"), redo) : "", _step.Name));
            _timer.Start();
        }

        private void Tick()
        {
            if (_over) return;
            bool running = false;
            try { running = !_shell.HasExited; } catch { }
            if (running)
            {
                if (!_late && _since.Elapsed.TotalMinutes >= Most) { _late = true; Kill(); }
                // (Si le jeu ne se laisse pas fermer, le lanceur ne reste pas bloqué avec lui.)
                else if (_late && _since.Elapsed.TotalMinutes >= Most + 1) End(_stopped ? null : TooLong());
                return;
            }
            _timer.Stop();
            try { _shell.Dispose(); } catch { }
            _shell = null;
            if (_stopped) { End(null); return; }
            try
            {
                BenchmarkRun r = BenchmarkRun.Read(Path.Combine(_preparing ? Preparing : _results, "resultats.csv"), _preparing ? 0 : _lines);
                if (r == null)
                {
                    End(_late ? TooLong() : L.T("Le jeu s'est fermé avant la fin du passage : benchmark arrêté.", "The game closed before the end of the run: benchmark stopped."));
                    return;
                }
                if (_preparing)
                {
                    // (Interrompue, elle a tout de même chargé la partie ; la prochaine fois la refera.)
                    if (!r.Interrupted && Prepared != null) Prepared();
                    _preparing = false;
                    _loaded.Add(Loaded);
                    Launch();
                    return;
                }
                _lines++;
                _note = "";
                r.Step = _step;
                if (!r.Disturbed)
                {
                    Kept.Add(r);
                    BenchmarkStep next = Plan.Next(Kept);
                    if (next == null) { End(null); return; }
                    Set(next);
                }
                // Le premier chargement de cette version de la console : ses derniers shaders sont
                // prêts maintenant. Ce n'est pas un passage raté.
                else if (r.Shaders && _loaded.Add(Loaded))
                    _note = L.T("Derniers shaders prêts, la mesure recommence. ", "Last shaders ready, measuring again. ");
                else
                {
                    if (Redone >= Retries)
                    {
                        End(Kept.Count > 0
                            ? L.T("Trop de passages perturbés : le résultat est incomplet.", "Too many disturbed runs: the result is not complete.")
                            : L.T("Tous les passages ont été perturbés (jeu figé, shaders pas encore prêts ou autre fenêtre devant) : relance le benchmark.", "Every run was disturbed (game frozen, shaders not ready yet or another window in front): run the benchmark again."));
                        return;
                    }
                    Redone++;
                }
                Launch();
            }
            catch (Exception ex) { End(L.T("Benchmark arrêté :\n", "Benchmark stopped:\n") + ex.Message); }
        }

        private string TooLong()
        {
            return string.Format(L.T("Le passage n'était pas terminé après {0} minutes : benchmark arrêté.\nLance le jeu une fois normalement pour vérifier qu'il arrive en partie, puis recommence sans toucher aux autres fenêtres.",
                "The run was not over after {0} minutes: benchmark stopped.\nStart the game normally once to check that it gets in game, then try again and leave the other windows alone."), Most);
        }

        private void End(string error)
        {
            if (_over) return;
            _over = true;
            _timer.Stop();
            _timer.Dispose();
            if (Kept.Count > 0) try { File.WriteAllText(Path.Combine(_results, "resume.txt"), Summary(), new UTF8Encoding(true)); } catch { }
            if (Ended != null) Ended(error);
        }

        /// benchmark\data refait d'après benchmark\partie : chaque passage part de la même partie.
        private void Fresh()
        {
            for (int i = 0; ; i++)
            {
                try { if (Directory.Exists(_data)) Directory.Delete(_data, true); break; }
                // (Un antivirus peut encore tenir un fichier juste après la fermeture du jeu.)
                catch (IOException) { if (i >= 10) throw; Thread.Sleep(300); }
                catch (UnauthorizedAccessException) { if (i >= 10) throw; Thread.Sleep(300); }
            }
            Copy(Path.Combine(_dir, "partie"), _data);
        }

        private static void Copy(string from, string to)
        {
            Directory.CreateDirectory(to);
            foreach (string f in Directory.GetFiles(from))
            {
                string dst = Path.Combine(to, Path.GetFileName(f));
                File.Copy(f, dst, true);
                File.SetAttributes(dst, FileAttributes.Normal);
            }
            foreach (string d in Directory.GetDirectories(from)) Copy(d, Path.Combine(to, Path.GetFileName(d)));
        }

        // ---------------- Résultat ----------------

        public bool IsAdvisor { get { return Plan.Advice != null; } }

        /// Le passage conseillé, une fois le test allé au bout ; sinon null.
        public BenchmarkRun Advice { get { return Plan.Advice != null ? Plan.Advice(Kept) : null; } }

        /// Ce que le dernier passage perd ou gagne sur le premier, en % ; null s'il en manque.
        public string Gap()
        {
            if (Kept.Count < 2 || Plan.Advice != null) return null;
            BenchmarkRun a = Kept[0], b = Kept[Kept.Count - 1];
            double gap = 100 * (b.Fps - a.Fps) / a.Fps;
            if (Math.Abs(gap) < 5)
                return string.Format(L.T("{0} et {1} : pas de différence nette (moins de 5 %).", "{0} and {1}: no clear difference (under 5%)."), a.Step.Name, b.Step.Name);
            return string.Format(CultureInfo.CurrentCulture, gap < 0
                ? L.T("{0} donne {2:0} % d'images en moins que {1}.", "{0} gives {2:0}% fewer frames than {1}.")
                : L.T("{0} donne {2:0} % d'images en plus que {1}.", "{0} gives {2:0}% more frames than {1}."), b.Step.Name, a.Step.Name, Math.Abs(gap));
        }

        private string Env(string name, string otherwise)
        {
            string v;
            return _env.TryGetValue(name, out v) ? v : otherwise;
        }

        public string Settings()
        {
            string upscaler = Env("LARP_UPSCALER", "off"), fg = Env("LARP_FRAME_GENERATION", "off");
            List<string> parts = new List<string> { Env("LARP_RESOLUTION", "?") };
            // Le conseiller change le reste d'un passage à l'autre.
            if (Plan.Advice != null) parts.Insert(0, "Series S");
            else
            {
                parts.Add(upscaler == "off" ? L.T("sans mise à l'échelle", "no upscaler") : upscaler.ToUpperInvariant() + " " + Env("LARP_UPSCALER_SCALE", "?"));
                parts.Add(fg == "off" ? L.T("sans frame gen", "no frame gen") : "frame gen x" + fg.TrimEnd('x'));
            }
            if (Env("LARP_TIER_A_TUNE", "") == "1") parts.Add(L.T("verrou 6 Go", "6 GB lock"));
            else if (_args.Contains("--card-budget")) parts.Add(L.T("verrou 8 Go", "8 GB lock"));
            return string.Join(", ", parts.ToArray());
        }

        public string Pc()
        {
            return string.Format(CultureInfo.CurrentCulture, "{0} ({1:0.#} {2}), {3}", Gpu.Name, Gpu.VramGb, L.T("Go", "GB"), Cpu.Name.Trim());
        }

        /// Le texte à coller dans Discord.
        public string Summary()
        {
            StringBuilder sb = new StringBuilder();
            sb.AppendLine("Amertune " + Updater.InstalledVersion(_root) + " - " + Plan.Title.ToLowerInvariant());
            foreach (BenchmarkRun r in Kept)
            {
                sb.Append(string.Format(CultureInfo.CurrentCulture, L.T("{0} : {1:0.0} images réelles par seconde (1 % le plus lent : {2:0.0})", "{0}: {1:0.0} real frames per second (1% low: {2:0.0})"), r.Step.Name, r.Fps, r.Low));
                sb.AppendLine(r.Clock > 0 ? ", " + r.Card : "");
            }
            BenchmarkRun advice = Advice;
            if (advice != null) sb.AppendLine(string.Format(CultureInfo.CurrentCulture, L.T("Réglage conseillé : {0} ({1:0} images affichées par seconde)", "Recommended: {0} ({1:0} shown frames per second)"), advice.Step.Name, advice.Shown));
            sb.AppendLine(Pc());
            sb.Append(Settings());
            return sb.ToString();
        }
    }

    /// Ce que le benchmark va mesurer : la résolution, puis un des deux tests.
    sealed class BenchmarkSetup : NeonForm
    {
        public BenchmarkPlan Plan;
        private const int Wide = 480;

        /// `inNative` : le mode du lanceur ; `hasNative` : cette installation l'a ; `absent` : pourquoi il ne se mesure pas.
        public BenchmarkSetup(string[] resolutions, string current, string native, bool prepare, string console, bool inNative, bool hasNative, string absent)
        {
            AsDialog("Benchmark");
            Grid t = new Grid(1) { Padding = Theme.Pad(20, 18, 20, 16) };
            Controls.Add(t);
            Card card = new Card(L.T("Résolution du test", "Test resolution"), 1);
            ComboBox res = new NeonCombo(Wide - 28);
            res.Items.AddRange(resolutions.Select(x => x == "native" ? native : x).ToArray());
            res.SelectedIndex = Math.Max(0, Array.IndexOf(resolutions, current));
            card.Controls.Add(res, 0, 1);
            t.Controls.Add(card);

            const int gap = 8, box = (Wide - 28 - gap) / 2;
            string why = absent.Length > 0 ? absent : null;
            ModeBox[] modes =
            {
                new ModeBox(L.T("Classique", "Classic"), box) { Note = L.T("Le mode habituel.", "The usual mode.") },
                new ModeBox(L.T("Natif", "Native"), box) { Note = why ?? L.T("Le mode expérimental.", "The experimental mode."), Enabled = why == null }
            };
            modes[inNative && why == null ? 1 : 0].Checked = true;
            if (hasNative)
            {
                Card mode = new Card(L.T("Mode de jeu des deux tests", "Game mode of both tests"), 1);
                Grid boxes = new Grid(2) { Margin = Theme.Pad(0, 4, 0, 6) };
                int tall = modes.Max(m => m.Wanted());
                for (int i = 0; i < modes.Length; i++)
                {
                    modes[i].Height = tall;
                    modes[i].Margin = Theme.Pad(0, 0, i == 0 ? gap : 0, 0);
                    boxes.Controls.Add(modes[i], i, 0);
                }
                mode.Controls.Add(boxes, 0, 1);
                t.Controls.Add(mode);
            }

            Label not = Theme.Text(Benchmark.NotTheGame);
            not.ForeColor = Theme.Warn;
            not.MaximumSize = new Size(Theme.S(Wide), 0);
            not.Margin = Theme.Pad(0, 0, 0, 12);
            t.Controls.Add(not);

            Action<BenchmarkPlan> choose = plan =>
            {
                Rectangle b = Screen.PrimaryScreen.Bounds;
                plan.Choice = plan.Resolution = resolutions[res.SelectedIndex];
                if (plan.Choice == "native") plan.Resolution = b.Width.ToString(CultureInfo.InvariantCulture) + "x" + b.Height.ToString(CultureInfo.InvariantCulture);
                Plan = plan;
                DialogResult = DialogResult.OK;
            };

            Button test = Big(t, L.T("TEST DE PERFORMANCE", "PERFORMANCE TEST"), L.T("2 passes", "2 runs"));
            Note(t, L.T("Mesure les versions Series S et Series X, environ 7 minutes.", "Measures the Series S and Series X versions, about 7 minutes."));
            Button advice = Big(t, L.T("CONSEILLER EN PERFORMANCES", "PERFORMANCE ADVISOR"), L.T("5 passes max", "5 runs at most"));
            string upscaler = Gpu.IsNvidia ? "dlss" : "fsr";
            Note(t, string.Format(L.T("Cherche la plus belle image pour 60 images par seconde fluides avec {0} et la frame gen, en Series S. 20 minutes au plus.",
                "Finds the best picture for a smooth 60 frames per second with {0} and frame gen, in Series S. 20 minutes at most."), upscaler.ToUpperInvariant()));
            if (hasNative)
            {
                Button both = Big(t, L.T("CLASSIQUE VS NATIF", "CLASSIC VS NATIVE"), L.T("2 passes", "2 runs"));
                both.Enabled = why == null;
                Note(t, why != null ? L.T("Compare les deux modes de jeu. Natif : ", "Compares the two game modes. Native: ") + why.Substring(0, 1).ToLowerInvariant() + why.Substring(1)
                    : string.Format(L.T("Mesure {0} en classique puis en natif, avec les mêmes réglages, et donne l'écart. Environ 7 minutes.", "Measures {0} in classic then in native, with the same settings, and tells the gap. About 7 minutes."), console == "series-x" ? "Series X" : "Series S"));
                both.Click += (s, e) => choose(BenchmarkPlan.Modes(console));
            }

            Label rest = Note(t, L.T("Les autres réglages sont ceux du lanceur. Le jeu se lance et se ferme tout seul. Manette, clavier et souris y sont bloqués pendant le test ; Alt+F4 l'arrête. Tes sauvegardes ne sont pas utilisées.",
                "The other settings are the launcher's. The game starts and closes by itself. Controller, keyboard and mouse are locked in it during the test; Alt+F4 stops it. Your saves are not used."));
            rest.Margin = Theme.Pad(0, 4, 0, 12);
            Label first = null;
            if (prepare)
                (first = Note(t, L.T("Cette fois, une passe de préparation des shaders s'ajoute avant la mesure : environ 4 minutes.", "This time, one run to prepare the shaders comes before measuring: about 4 minutes."))).ForeColor = Theme.Warn;
            foreach (ModeBox m in modes)
            {
                ModeBox mine = m;
                m.Click += (s, e) => { foreach (ModeBox other in modes) other.Checked = other == mine; if (first != null) first.Visible = mine != modes[1]; };
            }
            if (first != null) first.Visible = !modes[1].Checked;

            Button cancel = new NeonButton(L.T("Annuler", "Cancel"), Look.Outline) { DialogResult = DialogResult.Cancel, Anchor = AnchorStyles.Right, Margin = Padding.Empty };
            t.Controls.Add(cancel);
            CancelButton = cancel;
            test.Click += (s, e) => choose(BenchmarkPlan.Performance(modes[1].Checked));
            advice.Click += (s, e) => choose(BenchmarkPlan.Advisor(upscaler, modes[1].Checked));
        }

        /// Un grand bouton : le nom du test à gauche, son nombre de passes à droite.
        private static Button Big(Grid t, string name, string runs)
        {
            Button b = new NeonButton(name, Look.Sun) { Side = runs, AutoSize = false, Size = new Size(Theme.S(Wide), Theme.S(52)), AccessibleName = name + ", " + runs, Margin = Theme.Pad(0, 2, 0, 4) };
            t.Controls.Add(b);
            return b;
        }

        private static Label Note(Grid t, string text)
        {
            Label l = Theme.Small(text, Wide);
            l.Margin = Theme.Pad(0, 0, 0, 14);
            t.Controls.Add(l);
            return l;
        }
    }

    /// Le résultat du benchmark, et de quoi le copier.
    sealed class BenchmarkDialog : NeonForm
    {
        /// Le réglage choisi dans la liste, le conseillé au départ.
        public BenchmarkRun Picked;

        public BenchmarkDialog(Benchmark b)
        {
            AsDialog(L.T("Résultat du benchmark", "Benchmark result"));
            const int wide = 560;
            Grid t = new Grid(1) { Padding = Theme.Pad(20, 14, 20, 16) };
            Controls.Add(t);
            t.Controls.Add(new GlowText(b.Plan.Title, 24) { Margin = Theme.Pad(-8, 0, 0, 4) });

            BenchmarkRun advice = b.Advice;
            bool advisor = b.IsAdvisor;
            Card card = new Card(!advisor ? L.T("Images réelles par seconde", "Real frames per second") : advice != null ? L.T("Réglage conseillé pour ton PC", "Recommended for your PC") : L.T("Test incomplet : pas de réglage conseillé.", "Test not complete: no recommendation."), 1) { MinimumSize = new Size(Theme.S(wide), 0) };
            if (advice != null) card.Controls.Add(new GlowText(advice.Step.Name, 22) { Margin = Theme.Pad(-8, 0, 0, 10) });
            Row big = new Row { Margin = Theme.Pad(0, 0, 0, 10) };
            foreach (BenchmarkRun r in advisor ? new List<BenchmarkRun>() : b.Kept)
            {
                Grid one = new Grid(1) { Margin = Theme.Pad(0, 0, 44, 0) };
                one.Controls.Add(Theme.Text(r.Step.Name));
                one.Controls.Add(new GlowText(r.Fps.ToString("0.0", CultureInfo.CurrentCulture), 44) { Margin = Theme.Pad(-8, 0, 0, 0) });
                big.Controls.Add(one);
            }
            if (!advisor) card.Controls.Add(big);

            Button apply = new NeonButton(L.T("Appliquer ce réglage", "Apply these settings"), Look.Sun) { DialogResult = DialogResult.Yes, Enabled = false };
            Button edit = new NeonButton(L.T("Personnaliser", "Customize"), Look.Outline) { DialogResult = DialogResult.Retry, Enabled = false };
            Button[] use = { apply, edit };
            ResultTable runs = new ResultTable(4);
            if (advisor)
            {
                runs.Line(true, L.T("Réglage", "Settings"), L.T("Images réelles/s", "Real frames/s"), L.T("Images affichées/s", "Shown frames/s"), L.T("Fluide", "Smooth"));
                foreach (BenchmarkRun r in b.Kept)
                {
                    BenchmarkRun run = r;
                    NeonRadio pick = new NeonRadio(r.Step.Name + (r == advice ? L.T(" (conseillé)", " (recommended)") : ""));
                    pick.CheckedChanged += (s, e) => { if (pick.Checked) { Picked = run; foreach (Button x in use) x.Enabled = true; } };
                    runs.Choice(pick, r == advice, r.Fps.ToString("0.0", CultureInfo.CurrentCulture), r.Shown.ToString("0", CultureInfo.CurrentCulture), r.Smooth ? L.T("oui", "yes") : L.T("non", "no"));
                }
            }
            else runs.Line(true, L.T("Version", "Version"), L.T("1 % le plus lent", "1% low"), L.T("Pire image", "Worst frame"), L.T("Carte graphique", "Graphics card"));
            foreach (BenchmarkRun r in advisor ? new List<BenchmarkRun>() : b.Kept)
                runs.Line(false, r.Step.Name, r.Low.ToString("0.0", CultureInfo.CurrentCulture), r.Worst.ToString("0", CultureInfo.CurrentCulture) + " ms", r.Card);
            runs.Wide(0);
            card.Controls.Add(runs);
            t.Controls.Add(card);

            string note = b.Gap() ?? "";
            if (advice != null)
                note = advice.ReachesGoal
                    ? L.T("Le réglage conseillé arrive à 60 images affichées par seconde, fluides, avec la plus belle image possible.", "The recommended settings reach a smooth 60 shown frames per second, with the best picture possible.")
                    : L.T("Aucun réglage testé n'arrive à 60 images affichées par seconde fluides : c'est celui qui s'en approche le plus.", "No tested settings reach a smooth 60 shown frames per second: these come closest.");
            if (advisor)
                note += (note.Length > 0 ? "\n" : "") + L.T("Tu peux aussi choisir un autre réglage testé dans la liste, ou le personnaliser dans le launcher.", "You can also pick another tested setting in the list, or customize it in the launcher.");
            else
                note += (note.Length > 0 ? "\n" : "") + L.T("Pour comparer d'autres réglages, mesure-les l'un juste après l'autre. Moins de 5 % d'écart : pas de conclusion.",
                    "To compare other settings, measure one right after the other. A gap under 5%: no conclusion.");
            if (b.Redone > 0) note += (note.Length > 0 ? "\n" : "") + string.Format(L.T("Passages refaits car perturbés : {0}.", "Disturbed runs done again: {0}."), b.Redone);
            if (note.Length > 0)
            {
                Label said = Theme.Text(note);
                said.MaximumSize = new Size(Theme.S(wide), 0);
                said.Margin = Theme.Pad(0, 0, 0, 8);
                t.Controls.Add(said);
            }
            t.Controls.Add(Theme.Small(b.Pc() + "\n" + b.Settings() + "\n" + Benchmark.NotTheGame, wide));

            Row buttons = new Row { FlowDirection = FlowDirection.RightToLeft, Dock = DockStyle.Fill, Margin = Theme.Pad(0, 12, 0, 0) };
            Button close = new NeonButton(L.T("Fermer", "Close"), Look.Outline) { DialogResult = DialogResult.OK };
            Button copy = new NeonButton(L.T("Copier", "Copy"), Look.Outline);
            copy.Click += (s, e) =>
            {
                try { Clipboard.SetText(b.Summary()); copy.Text = L.T("Copié", "Copied"); }
                catch (ExternalException) { copy.Text = L.T("Réessaie", "Try again"); }
            };
            buttons.Controls.Add(close);
            buttons.Controls.Add(copy);
            if (advisor) buttons.Controls.AddRange(new Control[] { edit, apply });
            t.Controls.Add(buttons);
            AcceptButton = copy;
            CancelButton = close;
        }
    }

    // ------------------------------------------------------------------------
    // Mises à jour depuis les releases GitHub du dépôt.
    // La version installée est dans version.txt (écrit par tools\make-release.ps1).
    // ------------------------------------------------------------------------
    static class Updater
    {
        public const string Repo = "41437y/amertune";

        public sealed class Release
        {
            public string Tag, Version, ZipUrl, ZipName, SumsUrl;
        }

        // Fichiers et dossiers de l'utilisateur, jamais touchés par une mise à jour.
        private static readonly string[] Keep = { "amertune-launcher.ini", "amertune-env.ini", "game-dir.txt", "amertune-jouer.cmd", "amertune-menage.ps1" };
        private static readonly string[] KeepDirs = { "data/", "cache/", "logs/", "mods/", "benchmark/data/", "benchmark/resultats/", "Ma musique/", "My music/" };

        public static string InstalledVersion(string root)
        {
            try
            {
                string f = Path.Combine(root, "version.txt");
                if (File.Exists(f)) return File.ReadAllText(f).Trim();
            }
            catch { }
            return "0";
        }

        private static int[] Parse(string v)
        {
            MatchCollection m = Regex.Matches(v ?? "", @"\d+");
            int[] r = new int[4];
            for (int i = 0; i < Math.Min(4, m.Count); i++) int.TryParse(m[i].Value, out r[i]);
            return r;
        }

        public static bool IsNewer(string candidate, string installed)
        {
            int[] a = Parse(candidate), b = Parse(installed);
            for (int i = 0; i < 4; i++) { if (a[i] != b[i]) return a[i] > b[i]; }
            return false;
        }

        /// La dernière release publiée, ou null (pas de réseau, rien de publié…).
        public static Release Latest()
        {
            try
            {
                ServicePointManager.SecurityProtocol |= (SecurityProtocolType)3072;
                HttpWebRequest req = (HttpWebRequest)WebRequest.Create("https://api.github.com/repos/" + Repo + "/releases/latest");
                req.UserAgent = "Amertune-Launcher";
                req.Accept = "application/vnd.github+json";
                req.Timeout = 8000;
                string json;
                using (WebResponse resp = req.GetResponse())
                using (StreamReader sr = new StreamReader(resp.GetResponseStream()))
                    json = sr.ReadToEnd();

                Release r = new Release();
                Match tag = Regex.Match(json, "\"tag_name\"\\s*:\\s*\"([^\"]+)\"");
                if (!tag.Success) return null;
                r.Tag = tag.Groups[1].Value;
                foreach (Match m in Regex.Matches(json, "\"browser_download_url\"\\s*:\\s*\"([^\"]+)\""))
                {
                    string url = m.Groups[1].Value;
                    string name = Uri.UnescapeDataString(url.Substring(url.LastIndexOf('/') + 1));
                    if (Regex.IsMatch(name, @"^amertune-v[\d.]+-Win64\.zip$", RegexOptions.IgnoreCase)) { r.ZipUrl = url; r.ZipName = name; }
                    else if (name.Equals("SHA256SUMS.txt", StringComparison.OrdinalIgnoreCase)) r.SumsUrl = url;
                }
                if (r.ZipUrl == null) return null;
                // La version vient du nom du zip (le tag peut être écrit autrement).
                r.Version = Regex.Match(r.ZipName, @"v([\d.]+)-Win64", RegexOptions.IgnoreCase).Groups[1].Value;
                return r;
            }
            catch { return null; }
        }

        public static void Apply(string root, Release r, Action<int, string> report)
        {
            string tmpZip = Path.Combine(Path.GetTempPath(), "amertune-update-" + Guid.NewGuid().ToString("N") + ".zip");
            try
            {
                Downloader.Download(r.ZipUrl, tmpZip, null, (p, txt) => report(p * 9 / 10, r.ZipName + " " + txt));

                // Empreinte publiée avec la release, si elle y est.
                if (r.SumsUrl != null)
                {
                    string sums = Path.Combine(Path.GetTempPath(), "amertune-sums-" + Guid.NewGuid().ToString("N") + ".txt");
                    try
                    {
                        Downloader.Download(r.SumsUrl, sums, null, (p, txt) => { });
                        foreach (string line in File.ReadAllLines(sums))
                        {
                            string[] parts = line.Split(new[] { ' ', '\t' }, StringSplitOptions.RemoveEmptyEntries);
                            if (parts.Length >= 2 && parts[1].TrimStart(new[] { '*' }).Equals(r.ZipName, StringComparison.OrdinalIgnoreCase)
                                && !parts[0].Equals(Downloader.Sha256(tmpZip), StringComparison.OrdinalIgnoreCase))
                                throw new InvalidDataException(L.T("Empreinte SHA-256 incorrecte : ", "SHA-256 mismatch: ") + r.ZipName);
                        }
                    }
                    finally { try { File.Delete(sums); } catch { } }
                }

                report(92, L.T("Installation…", "Installing…"));
                string self = Path.GetFullPath(Application.ExecutablePath);
                using (ZipArchive zip = ZipFile.OpenRead(tmpZip))
                {
                    foreach (ZipArchiveEntry e in zip.Entries)
                    {
                        string n = e.FullName.Replace('\\', '/');
                        int slash = n.IndexOf('/');
                        if (slash < 0) continue;                  // tout est dans le dossier amertune-vX-Win64/
                        string rel = n.Substring(slash + 1);
                        if (rel.Length == 0 || rel.EndsWith("/")) continue;
                        if (Keep.Any(k => rel.Equals(k, StringComparison.OrdinalIgnoreCase))) continue;
                        if (KeepDirs.Any(d => rel.StartsWith(d, StringComparison.OrdinalIgnoreCase))) continue;
                        if (rel.Contains("..")) continue;

                        string dst = Path.GetFullPath(Path.Combine(root, rel.Replace('/', '\\')));
                        if (!dst.StartsWith(Path.GetFullPath(root), StringComparison.OrdinalIgnoreCase)) continue;
                        Directory.CreateDirectory(Path.GetDirectoryName(dst));
                        string tmp = dst + ".update.tmp";
                        e.ExtractToFile(tmp, true);
                        if (string.Equals(dst, self, StringComparison.OrdinalIgnoreCase))
                        {
                            // L'exe en cours ne peut pas être remplacé, mais il peut être renommé.
                            string old = self + ".old";
                            try { if (File.Exists(old)) File.Delete(old); } catch { }
                            File.Move(self, old);
                            File.Move(tmp, self);
                        }
                        else
                        {
                            if (File.Exists(dst)) File.Delete(dst);
                            File.Move(tmp, dst);
                        }
                    }
                }
                File.WriteAllText(Path.Combine(root, "version.txt"), r.Version, new UTF8Encoding(false));
                report(100, L.T("Mise à jour installée.", "Update installed."));
            }
            finally { try { if (File.Exists(tmpZip)) File.Delete(tmpZip); } catch { } }
        }

        /// Supprime l'ancien lanceur laissé par une mise à jour.
        public static void CleanupOld()
        {
            try
            {
                string old = Path.GetFullPath(Application.ExecutablePath) + ".old";
                if (File.Exists(old)) File.Delete(old);
            }
            catch { }
        }
    }
    // ------------------------------------------------------------------------
    // Raccourci de lancement : un .cmd fait sur mesure + un raccourci sur le Bureau
    // ------------------------------------------------------------------------
    sealed class AppGroup
    {
        public string Id, Fr, En;
        public string[] Services, ServiceNames, Processes;
        public AppGroup(string id, string fr, string en, string[] services, string[] serviceNames, string[] processes)
        {
            Id = id; Fr = fr; En = en; Services = services; ServiceNames = serviceNames; Processes = processes;
        }
        public override string ToString() { return L.T(Fr, En); }
        public bool NeedsAdmin { get { return Services.Length > 0 || ServiceNames.Length > 0 || Id == "explorer"; } }
    }

    static class AppGroups
    {
        private static readonly string[] None = new string[0];
        private static string[] A(params string[] s) { return s; }

        // Services : nom exact ; ServiceNames : nom affiché (jokers) ; Processes : sans .exe.
        public static readonly AppGroup[] All =
        {
            new AppGroup("gamebar", "Xbox Game Bar", "Xbox Game Bar", None, None, A("GameBar", "GameBarFTServer", "GameBarPresenceWriter", "XboxGameBarWidgets")),
            new AppGroup("xboxapp", "Application Xbox", "Xbox app", None, None, A("XboxPcApp", "XboxPcAppFT", "XboxPcTray", "XboxApp")),
            new AppGroup("gamingservices", "Gaming Services et services Xbox Live", "Gaming Services and Xbox Live services", A("XblAuthManager", "XblGameSave", "XboxNetApiSvc", "GamingServices", "GamingServicesNet"), None, A("GamingServices", "GamingServicesNet")),
            new AppGroup("nvapp", "NVIDIA App (overlay et enregistrement)", "NVIDIA App (overlay and recording)", A("NvContainerLocalSystem"), None, A("NVIDIA Overlay", "NVIDIA app", "NVIDIA Share")),
            new AppGroup("edge", "Microsoft Edge", "Microsoft Edge", A("edgeupdate", "edgeupdatem", "MicrosoftEdgeElevationService"), None, A("msedge", "msedgewebview2")),
            new AppGroup("chrome", "Google Chrome", "Google Chrome", A("gupdate", "gupdatem", "GoogleChromeElevationService"), A("Google Updater*"), A("chrome")),
            new AppGroup("firefox", "Mozilla Firefox", "Mozilla Firefox", A("MozillaMaintenance"), None, A("firefox")),
            new AppGroup("opera", "Opera et Opera GX", "Opera and Opera GX", None, None, A("opera", "opera_crashreporter", "opera_autoupdate")),
            new AppGroup("brave", "Brave", "Brave", A("brave", "bravem", "BraveElevationService"), None, A("brave")),
            new AppGroup("vivaldi", "Vivaldi", "Vivaldi", None, None, A("vivaldi", "update_notifier")),
            new AppGroup("otherbrowsers", "Autres navigateurs (Arc, Zen, LibreWolf, Floorp, Waterfox, Thorium, Chromium, DuckDuckGo)", "Other browsers (Arc, Zen, LibreWolf, Floorp, Waterfox, Thorium, Chromium, DuckDuckGo)", None, None, A("Arc", "zen", "librewolf", "floorp", "waterfox", "thorium", "chromium", "DuckDuckGo")),
            new AppGroup("onedrive", "Microsoft OneDrive", "Microsoft OneDrive", None, None, A("OneDrive")),
            new AppGroup("steam", "Steam", "Steam", A("Steam Client Service"), None, A("steam", "steamwebhelper")),
            new AppGroup("epic", "Epic Games Launcher", "Epic Games Launcher", None, A("Epic Online Services*"), A("EpicGamesLauncher", "EpicWebHelper", "EpicOnlineServicesUserHelper")),
            new AppGroup("gog", "GOG Galaxy", "GOG Galaxy", A("GalaxyClientService", "GalaxyCommunication"), None, A("GalaxyClient", "GalaxyClient Helper", "GOG Galaxy Notifications Renderer", "GalaxyCommunication")),
            new AppGroup("ea", "EA app", "EA app", A("EABackgroundService"), None, A("EADesktop", "EABackgroundService", "EALocalHostSvc", "EACefSubProcess", "Origin", "OriginWebHelperService")),
            new AppGroup("ubisoft", "Ubisoft Connect", "Ubisoft Connect", None, None, A("upc", "UbisoftConnect", "UplayWebCore", "UbisoftGameLauncher", "UbisoftGameLauncher64")),
            new AppGroup("battlenet", "Battle.net", "Battle.net", None, None, A("Battle.net", "Agent")),
            new AppGroup("rockstar", "Rockstar Games Launcher", "Rockstar Games Launcher", A("Rockstar Service"), A("Rockstar Game*"), A("RockstarService", "SocialClubHelper", "RockstarErrorHandler")),
            new AppGroup("riot", "Riot Client (sans Vanguard)", "Riot Client (Vanguard left alone)", None, None, A("RiotClientServices", "RiotClientUx", "RiotClientUxRender", "RiotClientCrashHandler")),
            new AppGroup("amazon", "Amazon Games", "Amazon Games", None, None, A("Amazon Games UI", "Amazon Games Services")),
            new AppGroup("playnite", "Playnite", "Playnite", None, None, A("Playnite.DesktopApp", "Playnite.FullscreenApp")),
            new AppGroup("heroic", "Heroic Games Launcher", "Heroic Games Launcher", None, None, A("Heroic")),
            new AppGroup("itch", "itch.io", "itch.io", None, None, A("itch")),
            new AppGroup("overwolf", "Overwolf et CurseForge", "Overwolf and CurseForge", None, None, A("Overwolf", "OverwolfBrowser", "OverwolfHelper", "OverwolfHelper64", "CurseForge")),
            new AppGroup("claude", "Claude (application de bureau)", "Claude (desktop app)", None, None, A("claude")),
            new AppGroup("parsec", "Parsec", "Parsec", A("Parsec"), A("Parsec*"), A("parsecd", "pservice")),
            new AppGroup("razer", "Razer Synapse et Chroma", "Razer Synapse and Chroma", None, A("Razer Chroma*"), A("RzSDKServer", "RzSDKClient", "RzSDKService", "RzChromaStreamServer", "RazerAppEngine")),
            new AppGroup("tailscale", "Tailscale", "Tailscale", A("Tailscale"), A("Tailscale*"), A("tailscale-ipn")),
            new AppGroup("zerotier", "ZeroTier", "ZeroTier", A("ZeroTierOneService"), A("ZeroTier*"), A("zerotier_desktop_ui", "zerotier-one_x64")),
            new AppGroup("daemon", "DAEMON Tools", "DAEMON Tools", A("DiscSoftBusServiceLite"), A("Disc Soft*", "DAEMON Tools*"), A("DTShellHlp", "DTAgent")),
            new AppGroup("xtu", "Intel Extreme Tuning Utility (XTU)", "Intel Extreme Tuning Utility (XTU)", A("XTU3SERVICE"), A("Intel(R) Extreme Tuning*"), None),
            new AppGroup("3dmark", "3DMark", "3DMark", None, A("Futuremark*"), None),
            new AppGroup("apple", "iTunes (Apple Mobile Device)", "iTunes (Apple Mobile Device)", A("Apple Mobile Device Service"), None, None),
            new AppGroup("winrar", "WinRAR", "WinRAR", None, None, A("WinRAR", "Rar", "UnRAR")),
            new AppGroup("notepad", "Bloc-notes", "Notepad", None, None, A("notepad")),
            new AppGroup("recomp", "Autres lanceurs (VODKA, Recomp Launcher)", "Other launchers (VODKA, Recomp Launcher)", None, None, A("RecompLauncher", "vodka-launcher")),
            new AppGroup("phonelink", "Mobile connecté (Phone Link)", "Phone Link", None, None, A("PhoneExperienceHost")),
            new AppGroup("widgets", "Widgets Windows", "Windows Widgets", None, None, A("Widgets", "WidgetService")),
            new AppGroup("securitytray", "Sécurité Windows (icône) et SmartScreen", "Windows Security (tray icon) and SmartScreen", None, None, A("SecurityHealthSystray", "smartscreen")),
            new AppGroup("winupdate", "Windows Update", "Windows Update", A("wuauserv", "UsoSvc", "DoSvc", "BITS"), None, None),
            new AppGroup("search", "Recherche Windows", "Windows Search", A("WSearch"), None, None),
            new AppGroup("sysmain", "SysMain (préchargement des applis)", "SysMain (app prefetching)", A("SysMain"), None, None),
            new AppGroup("telemetry", "Télémétrie et rapports d'erreurs Windows", "Windows telemetry and error reporting", A("DiagTrack", "WerSvc", "PcaSvc"), None, None),
            new AppGroup("notifications", "Notifications Windows", "Windows notifications", A("WpnService"), None, None),
            new AppGroup("print", "Impression (spouleur)", "Printing (spooler)", A("Spooler"), None, None),
            new AppGroup("maps", "Cartes et localisation Windows", "Windows Maps and location", A("MapsBroker", "lfsvc"), None, None),
            new AppGroup("explorer", "Explorateur Windows (barre des tâches et bureau)", "File Explorer (taskbar and desktop)", None, None, None),
        };

        public static AppGroup Find(string id)
        {
            foreach (AppGroup g in All) if (g.Id == id) return g;
            return null;
        }
    }

    /// Cartes de 6 Go ou moins : au-dessus du mode Performance, la mémoire se remplit dans les scènes chargées.
    static class VramWarning
    {
        public const string Performance = "0.50";

        /// Le réglage tel que l'avertissement le compte : l'échelle ne dit rien sans mise à l'échelle.
        private static string Key(Config c) { return c.Upscaler == "off" ? "off" : c.Upscaler + "-" + c.Scale; }

        public static bool Above(Config c)
        {
            double s;
            return c.Upscaler == "off" || !double.TryParse(c.Scale, NumberStyles.Float, CultureInfo.InvariantCulture, out s) || s > 0.501;
        }

        public static bool Needed(Config c, ulong vram)
        {
            return vram != 0 && vram <= 6800UL << 20 && Above(c) && !c.VramWarned.Split(',').Contains(Key(c));
        }

        public static void Seen(Config c)
        {
            if (!c.VramWarned.Split(',').Contains(Key(c))) c.VramWarned = c.VramWarned == "" ? Key(c) : c.VramWarned + "," + Key(c);
        }

        public static void Lighten(Config c, bool nvidia)
        {
            if (c.Upscaler == "off") c.Upscaler = nvidia ? "dlss" : "fsr";
            c.Scale = Performance;
        }

        public static string Text(ulong vram)
        {
            return string.Format(L.T(
                "Carte graphique de {0:0} Go. Dans les scènes chargées, sa mémoire se remplit : des textures peuvent s'afficher en retard et le jeu peut se figer par moments. Le mode Performance allège la carte, sans supprimer complètement le problème.",
                "{0:0} GB graphics card. In busy scenes its memory fills up: textures may load late and the game may freeze at times. Performance mode lightens the load on the card, but does not remove the problem entirely."),
                Math.Round(vram / (1024.0 * 1024.0 * 1024.0)));
        }

        public static string Switch { get { return L.T("Passer en Performance", "Switch to Performance"); } }
        public static string Keep { get { return L.T("Garder mon réglage", "Keep my setting"); } }

        /// Yes : Performance ; No : le réglage reste ; Cancel : fenêtre fermée.
        public static DialogResult Ask(IWin32Window owner, ulong vram)
        {
            return NeonMessage.Ask(owner, Text(vram), "Amertune", MessageBoxIcon.Warning, Switch, Keep);
        }
    }

    /// Un message au style du lanceur, avec les choix et les réponses d'un MessageBox.
    sealed class NeonMessage : NeonForm
    {
        private readonly string _text;
        private readonly bool _named;

        public static DialogResult Show(IWin32Window owner, string text, string title, MessageBoxButtons buttons, MessageBoxIcon icon)
        {
            return Show(owner, text, title, buttons, icon, MessageBoxDefaultButton.Button1);
        }

        public static DialogResult Show(IWin32Window owner, string text, string title, MessageBoxButtons buttons, MessageBoxIcon icon, MessageBoxDefaultButton first)
        {
            using (NeonMessage m = new NeonMessage(text, title, buttons, icon, first == MessageBoxDefaultButton.Button2 ? 1 : 0))
            {
                (icon == MessageBoxIcon.Information ? System.Media.SystemSounds.Asterisk : icon == MessageBoxIcon.Warning ? System.Media.SystemSounds.Exclamation : System.Media.SystemSounds.Hand).Play();
                DialogResult r = m.ShowDialog(owner);
                // Fermer la fenêtre d'une question sans « Annuler » vaut non.
                return r == DialogResult.Cancel && buttons == MessageBoxButtons.YesNo ? DialogResult.No : r;
            }
        }

        /// Deux choix nommés (Yes, No). Fermer la fenêtre ou Échap ne choisit rien : Cancel.
        public static DialogResult Ask(IWin32Window owner, string text, string title, MessageBoxIcon icon, string yes, string no)
        {
            using (NeonMessage m = new NeonMessage(text, title, MessageBoxButtons.YesNo, icon, 0, yes, no))
            {
                System.Media.SystemSounds.Exclamation.Play();
                return m.ShowDialog(owner);
            }
        }

        public NeonMessage(string text, string title, MessageBoxButtons buttons, MessageBoxIcon icon, int first) : this(text, title, buttons, icon, first, null, null) { }

        public NeonMessage(string text, string title, MessageBoxButtons buttons, MessageBoxIcon icon, int first, string yes, string no)
        {
            AsDialog(title);
            _text = text;
            KeyPreview = true;
            Grid page = new Grid(1) { Padding = Theme.Pad(20, 18, 20, 16) };
            Controls.Add(page);
            Card card = new Card(null, 2) { MinimumSize = new Size(Theme.S(340), 0) };
            card.Controls.Add(new Badge(icon) { Margin = Theme.Pad(0, 2, 16, 0) }, 0, 0);
            Grid lines = new Grid(1) { Anchor = AnchorStyles.Left };
            foreach (string line in text.Replace("\r", "").TrimEnd('\n').Split('\n'))
            {
                Label l = Theme.Text(line.Length == 0 ? " " : line);
                l.MaximumSize = new Size(Theme.S(480), 0);
                l.ForeColor = line.StartsWith("✔") ? Theme.Good : line.StartsWith("⚠") ? Theme.Warn : line.StartsWith("✖") ? Theme.Bad : Theme.Ink;
                lines.Controls.Add(l);
            }
            card.Controls.Add(lines, 1, 0);
            page.Controls.Add(card);

            Row row = new Row { FlowDirection = FlowDirection.RightToLeft, Dock = DockStyle.Fill, Margin = Theme.Pad(0, 2, 0, 0) };
            List<KeyValuePair<string, DialogResult>> choices = new List<KeyValuePair<string, DialogResult>>();
            if (buttons == MessageBoxButtons.OK) choices.Add(new KeyValuePair<string, DialogResult>("OK", DialogResult.OK));
            else
            {
                choices.Add(new KeyValuePair<string, DialogResult>(yes ?? L.T("Oui", "Yes"), DialogResult.Yes));
                choices.Add(new KeyValuePair<string, DialogResult>(no ?? L.T("Non", "No"), DialogResult.No));
                if (buttons == MessageBoxButtons.YesNoCancel) choices.Add(new KeyValuePair<string, DialogResult>(L.T("Annuler", "Cancel"), DialogResult.Cancel));
            }
            Button last = null;
            for (int i = choices.Count - 1; i >= 0; i--)
            {
                Button b = new NeonButton(choices[i].Key, i == first ? Look.Sun : Look.Outline) { DialogResult = choices[i].Value, MinimumSize = new Size(Theme.S(92), 0), TabIndex = i };
                row.Controls.Add(b);
                if (i == first) { AcceptButton = b; Load += (s, e) => ActiveControl = b; }
                if (last == null) last = b;
            }
            _named = yes != null;
            if (!_named) CancelButton = last;
            page.Controls.Add(row);
        }

        /// Ctrl+C copie le texte, comme dans un message de Windows.
        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            if (_named && e.KeyCode == Keys.Escape) { DialogResult = DialogResult.Cancel; return; }
            if (!e.Control || e.KeyCode != Keys.C) return;
            try { Clipboard.SetText(Text + "\r\n\r\n" + _text.Replace("\r", "").Replace("\n", "\r\n")); }
            catch (ExternalException) { }
        }
    }

    /// Le choix d'un dossier : les disques et leurs dossiers, ou un chemin tapé.
    sealed class FolderDialog : NeonForm
    {
        private readonly TreeView _tree;
        private readonly TextBox _path;

        /// Le dossier choisi.
        public string SelectedPath { get { return _path.Text.Trim().Trim('"'); } }

        public FolderDialog(string what, string current)
        {
            AsDialog(L.T("Choisir un dossier", "Pick a folder"));
            Grid page = new Grid(1) { Padding = Theme.Pad(20, 18, 20, 16) };
            Controls.Add(page);
            Card card = new Card(null, 1);
            Label said = Theme.Text(what);
            said.MaximumSize = new Size(Theme.S(480), 0);
            card.Controls.Add(said);
            _tree = new FolderTree(480, 340);
            card.Controls.Add(_tree);
            _path = new TextBox { Width = Theme.S(480), BorderStyle = BorderStyle.FixedSingle, BackColor = Theme.Field, ForeColor = Theme.Ink, Font = Theme.Body(13.5), Margin = Theme.Pad(0, 2, 0, 2), AccessibleName = L.T("Chemin du dossier", "Folder path") };
            card.Controls.Add(_path);
            page.Controls.Add(card);

            Row row = new Row { FlowDirection = FlowDirection.RightToLeft, Dock = DockStyle.Fill, Margin = Theme.Pad(0, 2, 0, 0) };
            Button cancel = new NeonButton(L.T("Annuler", "Cancel"), Look.Outline) { DialogResult = DialogResult.Cancel };
            Button ok = new NeonButton("OK", Look.Sun) { MinimumSize = new Size(Theme.S(92), 0), DialogResult = DialogResult.OK };
            row.Controls.Add(cancel);
            row.Controls.Add(ok);
            page.Controls.Add(row);
            AcceptButton = ok;
            CancelButton = cancel;
            _path.TextChanged += (s, e) => ok.Enabled = Exists(SelectedPath);

            Place(L.T("Bureau", "Desktop"), Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory));
            Place(L.T("Documents", "Documents"), Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments));
            Place(L.T("Téléchargements", "Downloads"), Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads"));
            foreach (DriveInfo d in DriveInfo.GetDrives()) Disk(d);
            _tree.BeforeExpand += (s, e) => Fill(e.Node);
            // (L'arbre choisit de lui-même une ligne en recevant le focus : seul un geste compte.)
            _tree.AfterSelect += (s, e) => { if (e.Action != TreeViewAction.Unknown) _path.Text = (string)e.Node.Tag; };
            _path.Text = current;
            ok.Enabled = Exists(SelectedPath);
            Shown += (s, e) => { Follow(current); _tree.Focus(); };
        }

        private static bool Exists(string path)
        {
            try { return path.Length > 0 && Path.IsPathRooted(path) && Directory.Exists(path); }
            catch (ArgumentException) { return false; }
        }

        private void Place(string name, string path)
        {
            if (Exists(path)) _tree.Nodes.Add(Node(name, path, 0));
        }

        private void Disk(DriveInfo d)
        {
            string letter = d.Name.TrimEnd('\\'), label = "";
            // Un disque réseau absent bloquerait la fenêtre : il garde sa lettre, sans son nom.
            try { if (d.DriveType != DriveType.Network) { if (!d.IsReady) return; label = d.VolumeLabel; } }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            _tree.Nodes.Add(Node(label.Length == 0 ? letter : label + " (" + letter + ")", d.Name, 1));
        }

        private static TreeNode Node(string name, string path, int image)
        {
            TreeNode n = new TreeNode(name, image, image) { Tag = path };
            n.Nodes.Add("");
            return n;
        }

        /// Les sous-dossiers d'un dossier, lus quand on l'ouvre.
        private void Fill(TreeNode n)
        {
            if (n.Nodes.Count != 1 || n.Nodes[0].Tag != null) return;
            _tree.BeginUpdate();
            n.Nodes.Clear();
            try
            {
                foreach (DirectoryInfo d in new DirectoryInfo((string)n.Tag).GetDirectories().OrderBy(x => x.Name, StringComparer.CurrentCultureIgnoreCase))
                    if ((d.Attributes & (FileAttributes.Hidden | FileAttributes.System)) == 0) n.Nodes.Add(Node(d.Name, d.FullName, 0));
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            _tree.EndUpdate();
        }

        /// Ouvre l'arbre jusqu'à `path`.
        private void Follow(string path)
        {
            if (!Exists(path)) return;
            string full = Path.GetFullPath(path).TrimEnd('\\') + "\\";
            TreeNode at = _tree.Nodes.Cast<TreeNode>().FirstOrDefault(n => n.ImageIndex == 1 && full.StartsWith((string)n.Tag, StringComparison.OrdinalIgnoreCase));
            TreeNode found = at;
            while (at != null)
            {
                found = at;
                if (((string)at.Tag).TrimEnd('\\').Length + 1 >= full.Length) break;
                Fill(at);
                at = at.Nodes.Cast<TreeNode>().FirstOrDefault(n => full.StartsWith(((string)n.Tag).TrimEnd('\\') + "\\", StringComparison.OrdinalIgnoreCase));
            }
            if (found == null) return;
            _tree.SelectedNode = found;
            found.EnsureVisible();
        }
    }

    sealed class ShortcutDialog : NeonForm
    {
        private readonly Config _cfg;
        private readonly CheckedListBox _list;
        private readonly CheckBox _discord, _power, _intro, _bypass;

        public ShortcutDialog(Config cfg)
        {
            _cfg = cfg;
            AsDialog(L.T("Raccourci de lancement", "Launch shortcut"));
            Grid page = new Grid(1) { Padding = Theme.Pad(20, 18, 20, 16) };
            Controls.Add(page);
            Card t = new Card(null, 1);
            page.Controls.Add(t);

            Label what = Theme.Text(L.T("Le raccourci posé sur le Bureau lance un fichier .cmd fait d'après ces choix. Applis à fermer pendant la partie :",
                                        "The desktop shortcut runs a .cmd file made from these choices. Apps to close while playing:"));
            what.MaximumSize = new Size(Theme.S(480), 0);
            t.Controls.Add(what);
            _list = new NeonList(480, 276);
            HashSet<string> chosen = new HashSet<string>(cfg.CutApps.Split(new[] { ',' }, StringSplitOptions.RemoveEmptyEntries).Select(x => x.Trim()));
            foreach (AppGroup g in AppGroups.All) _list.Items.Add(g, chosen.Contains(g.Id));
            t.Controls.Add(_list);

            Row quick = new Row { Margin = Theme.Pad(-4, 0, 0, 8) };
            Button all = new NeonButton(L.T("Tout cocher", "Check all"), Look.Small);
            Button none = new NeonButton(L.T("Tout décocher", "Uncheck all"), Look.Small);
            all.Click += (s, e) => { for (int i = 0; i < _list.Items.Count; i++) _list.SetItemChecked(i, true); };
            none.Click += (s, e) => { for (int i = 0; i < _list.Items.Count; i++) _list.SetItemChecked(i, false); };
            quick.Controls.Add(all);
            quick.Controls.Add(none);
            t.Controls.Add(quick);

            _discord = Check(t, L.T("Discord : optimisation de l'usage RAM", "Discord: RAM usage optimisation"), cfg.TrimDiscord);
            _power = Check(t, L.T("Plan d'alimentation « Performances élevées »", "\"High performance\" power plan"), cfg.PowerPlan);
            _intro = Check(t, L.T("Passer l'intro", "Skip the intro"), cfg.SkipIntro);
            _bypass = Check(t, L.T("Lancer le jeu directement, sans ouvrir le lanceur", "Start the game directly, without opening the launcher"), cfg.Bypass);

            page.Controls.Add(Theme.Small(L.T("Fermer des services demande les droits administrateur : Windows le demandera au lancement. Tout est rétabli à la fermeture du jeu, sauf le plan d'alimentation.",
                                              "Closing services needs administrator rights: Windows asks at launch. Everything comes back when the game closes, except the power plan."), 508));

            Row buttons = new Row { FlowDirection = FlowDirection.RightToLeft, Dock = DockStyle.Fill, Margin = Theme.Pad(0, 12, 0, 0) };
            Button ok = new NeonButton(L.T("Créer le raccourci", "Create the shortcut"), Look.Sun) { DialogResult = DialogResult.OK };
            Button cancel = new NeonButton(L.T("Annuler", "Cancel"), Look.Outline) { DialogResult = DialogResult.Cancel };
            buttons.Controls.Add(ok);
            buttons.Controls.Add(cancel);
            page.Controls.Add(buttons);
            AcceptButton = ok;
            CancelButton = cancel;
            ok.Click += (s, e) => Store();
        }

        private static CheckBox Check(TableLayoutPanel t, string text, bool on)
        {
            CheckBox c = new NeonCheck(text) { Checked = on, MaximumSize = new Size(Theme.S(480), 0) };
            t.Controls.Add(c);
            return c;
        }

        private void Store()
        {
            _cfg.CutApps = string.Join(",", _list.CheckedItems.Cast<AppGroup>().Select(g => g.Id).ToArray());
            _cfg.TrimDiscord = _discord.Checked;
            _cfg.PowerPlan = _power.Checked;
            _cfg.SkipIntro = _intro.Checked;
            _cfg.Bypass = _bypass.Checked;
        }
    }

    /// Le dossier de la radio « Ma musique » : les morceaux du joueur, lus par le jeu à son démarrage.
    static class MusicFolder
    {
        /// Le crée avec un mode d'emploi, sauf s'il existe déjà, sous l'un ou l'autre nom.
        public static void Ensure(string root)
        {
            try
            {
                if (Directory.Exists(Path.Combine(root, "Ma musique")) || Directory.Exists(Path.Combine(root, "My music"))) return;
                string dir = Path.Combine(root, L.T("Ma musique", "My music"));
                Directory.CreateDirectory(dir);
                File.WriteAllText(Path.Combine(dir, L.T("LISEZ-MOI.txt", "README.txt")), L.T(
                    "Déposer ici des morceaux (mp3, m4a, flac, wav, aac), directement ou dans des sous-dossiers.\r\n"
                    + "Au prochain lancement du jeu, leur station apparaît dans la roue des radios.\r\n"
                    + "Dossier sans morceau : pas de station.\r\n",
                    "Drop songs here (mp3, m4a, flac, wav, aac), directly or in subfolders.\r\n"
                    + "The next time the game starts, their station is in the radio wheel.\r\n"
                    + "No song in the folder: no station.\r\n"), new UTF8Encoding(true));
            }
            catch { }
        }
    }

    static class ShortcutMaker
    {
        internal const string CmdName = "amertune-jouer.cmd";
        private const string PsName = "amertune-menage.ps1";

        /// Écrit le .cmd et son script PowerShell à côté du lanceur, puis le raccourci sur le Bureau.
        /// env/args : la commande du jeu quand le .cmd le lance directement, sinon null.
        public static string Write(string root, Config cfg, string exe, Dictionary<string, string> env, List<string> args)
        {
            List<AppGroup> groups = cfg.CutApps.Split(new[] { ',' }, StringSplitOptions.RemoveEmptyEntries)
                .Select(id => AppGroups.Find(id.Trim())).Where(g => g != null).ToList();
            bool cutExplorer = groups.Any(g => g.Id == "explorer");

            Directory.CreateDirectory(Path.Combine(root, "cache"));
            Directory.CreateDirectory(Path.Combine(root, "logs"));
            UTF8Encoding utf8 = new UTF8Encoding(false);
            File.WriteAllText(Path.Combine(root, PsName), Ps(groups, cutExplorer).Replace("\n", "\r\n"), new UTF8Encoding(true));
            string cmd = Path.Combine(root, CmdName);
            File.WriteAllText(cmd, CmdText(root, cfg, groups, exe, env, args), utf8);

            // Raccourci sur le Bureau, qui mène au .cmd.
            string lnk = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), "Amertune.lnk");
            Type shellType = Type.GetTypeFromProgID("WScript.Shell");
            object shell = Activator.CreateInstance(shellType);
            try
            {
                object sc = shellType.InvokeMember("CreateShortcut", BindingFlags.InvokeMethod, null, shell, new object[] { lnk });
                Type t = sc.GetType();
                t.InvokeMember("TargetPath", BindingFlags.SetProperty, null, sc, new object[] { cmd });
                t.InvokeMember("WorkingDirectory", BindingFlags.SetProperty, null, sc, new object[] { root });
                t.InvokeMember("IconLocation", BindingFlags.SetProperty, null, sc, new object[] { Application.ExecutablePath + ",0" });
                t.InvokeMember("Description", BindingFlags.SetProperty, null, sc, new object[] { "Amertune" });
                t.InvokeMember("Save", BindingFlags.InvokeMethod, null, sc, null);
                Marshal.ReleaseComObject(sc);
            }
            finally { Marshal.ReleaseComObject(shell); }
            return lnk;
        }

        internal static string CmdText(string root, Config cfg, List<AppGroup> groups, string exe, Dictionary<string, string> env, List<string> args)
        {
            bool needsAdmin = groups.Any(g => g.NeedsAdmin);
            bool cleanup = groups.Count > 0;
            bool bypass = env != null && args != null;
            StringBuilder b = new StringBuilder();
            b.AppendLine("@echo off");
            b.AppendLine("chcp 65001 >nul");
            b.AppendLine("title Amertune");
            b.AppendLine("rem Fait par Amertune Launcher le " + DateTime.Now.ToString("dd/MM/yyyy HH:mm", CultureInfo.InvariantCulture) + ". Pour le changer, recree-le depuis le lanceur.");
            b.AppendLine("rem Applis fermees : " + (groups.Count == 0 ? "aucune" : string.Join(", ", groups.Select(g => g.Id).ToArray())));
            b.AppendLine("set \"ROOT=%~dp0\"");
            if (needsAdmin)
            {
                b.AppendLine("net session >nul 2>&1");
                b.AppendLine("if %errorlevel% neq 0 (");
                b.AppendLine("    powershell -NoProfile -Command \"Start-Process -FilePath '%~f0' -Verb RunAs\"");
                b.AppendLine("    exit /b");
                b.AppendLine(")");
            }
            b.AppendLine("cd /d \"%ROOT%\"");
            b.AppendLine("echo.");
            b.AppendLine("echo   AMERTUNE");
            b.AppendLine("echo.");
            b.AppendLine("del \"%ROOT%cache\\amertune-fin.flag\" >nul 2>&1");
            if (cleanup) b.AppendLine("powershell -NoProfile -ExecutionPolicy Bypass -File \"%ROOT%" + PsName + "\" -Mode stop");
            if (cfg.PowerPlan)
            {
                b.AppendLine("powercfg /setactive SCHEME_MIN >nul 2>&1");
                b.AppendLine("echo      Plan d'alimentation : performances elevees.");
            }
            if (cfg.TrimDiscord)
            {
                b.AppendLine("start \"\" /b powershell -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"%ROOT%" + PsName + "\" -Mode discord");
                b.AppendLine("echo      Discord : usage RAM optimise.");
            }
            b.AppendLine("echo.");

            bool native = bypass && Native.Present(root);
            if (native) foreach (string line in ShortcutUpgrade.NativeBefore(ShortcutUpgrade.LauncherPath(root))) b.AppendLine(line);
            if (bypass)
            {
                b.AppendLine("rem ---- Lancement direct, reglages du lanceur au moment de la creation ----");
                b.AppendLine("for /f \"delims==\" %%V in ('set LARP_ 2^>nul') do set \"%%V=\"");
                foreach (var kv in env.OrderBy(k => k.Key, StringComparer.Ordinal))
                    b.AppendLine("set \"" + kv.Key + "=" + Esc(kv.Value) + "\"");
                b.AppendLine("echo      Bon jeu. Journal : %ROOT%logs\\play.log");
                foreach (string line in ShortcutUpgrade.Before()) b.AppendLine(line);
                b.AppendLine("\"" + Esc(exe) + "\" " + Esc(string.Join(" ", args)) + " > \"%ROOT%logs\\play.log\" 2>&1");
                foreach (string line in ShortcutUpgrade.After(ShortcutUpgrade.LauncherPath(root))) b.AppendLine(line);
            }
            else
            {
                b.AppendLine("echo      Lance le jeu depuis le lanceur.");
                b.AppendLine("start \"\" /wait \"%ROOT%" + Path.GetFileName(Application.ExecutablePath) + "\"");
                b.AppendLine("powershell -NoProfile -ExecutionPolicy Bypass -File \"%ROOT%" + PsName + "\" -Mode wait");
            }

            if (native) b.AppendLine(ShortcutUpgrade.NativeAfter);
            b.AppendLine("echo.");
            b.AppendLine("echo   Jeu ferme. Remise en etat...");
            b.AppendLine("type nul > \"%ROOT%cache\\amertune-fin.flag\"");
            if (cleanup) b.AppendLine("powershell -NoProfile -ExecutionPolicy Bypass -File \"%ROOT%" + PsName + "\" -Mode restore");
            b.AppendLine("exit /b");

            return b.ToString().Replace("\r\n", "\n").Replace("\n", "\r\n");
        }

        /// % doublé pour un .cmd.
        private static string Esc(string v) { return v.Replace("%", "%%"); }

        private static string PsList(IEnumerable<string> items)
        {
            string[] a = items.Distinct().Select(x => "'" + x.Replace("'", "''") + "'").ToArray();
            return a.Length == 0 ? "@()" : "@(" + string.Join(",", a) + ")";
        }

        private static string Ps(List<AppGroup> groups, bool cutExplorer)
        {
            StringBuilder p = new StringBuilder();
            p.AppendLine("# Fait par Amertune Launcher : ferme les applis choisies pendant la partie, puis les retablit.");
            p.AppendLine("#   -Mode stop | restore | wait | discord");
            p.AppendLine("param([string]$Mode = 'stop')");
            p.AppendLine("$root = Split-Path -Parent $MyInvocation.MyCommand.Path");
            p.AppendLine("$state = Join-Path $root 'cache\\amertune-services-arretes.txt'");
            p.AppendLine("$fin = Join-Path $root 'cache\\amertune-fin.flag'");
            p.AppendLine("$winlogon = 'HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon'");
            p.AppendLine("$serviceNames = " + PsList(groups.SelectMany(g => g.Services)));
            p.AppendLine("$serviceDisplay = " + PsList(groups.SelectMany(g => g.ServiceNames)));
            p.AppendLine("$procs = " + PsList(groups.SelectMany(g => g.Processes)));
            p.AppendLine("$cutExplorer = $" + (cutExplorer ? "true" : "false"));
            p.Append(@"
function Kill-List($names) {
    if ($names.Count -eq 0) { return }
    Get-Process -Name $names -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}
function Game-Running { [bool](Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'larp*' -or $_.Name -eq '" + Native.GameName + @"' }) }

switch ($Mode) {
  'stop' {
    $stopped = @()
    foreach ($s in Get-Service) {
        if ($s.Status -ne 'Running') { continue }
        $hit = $serviceNames -contains $s.Name
        if (-not $hit) { foreach ($d in $serviceDisplay) { if ($s.DisplayName -like $d) { $hit = $true; break } } }
        if ($hit) { try { Stop-Service -Name $s.Name -Force -NoWait -ErrorAction Stop; $stopped += $s.Name } catch {} }
    }
    Set-Content -LiteralPath $state -Value $stopped -Encoding UTF8
    Write-Host ('     Services arretes : ' + $stopped.Count)
    Kill-List $procs
    Start-Sleep -Milliseconds 800
    Kill-List $procs
    Write-Host '     Applis fermees.'
    if ($cutExplorer) {
        Set-ItemProperty -Path $winlogon -Name AutoRestartShell -Value 0 -Type DWord
        Get-Process -Name explorer -ErrorAction SilentlyContinue | Stop-Process -Force
        Start-Sleep -Milliseconds 800
        Kill-List @('SearchHost','StartMenuExperienceHost','ShellExperienceHost','TextInputHost')
        Write-Host '     Explorateur Windows coupe (il revient apres la partie).'
    }
  }
  'restore' {
    if ($cutExplorer) {
        Set-ItemProperty -Path $winlogon -Name AutoRestartShell -Value 1 -Type DWord
        if (-not (Get-Process -Name explorer -ErrorAction SilentlyContinue)) {
            & runas.exe /trustlevel:0x20000 ""$env:windir\explorer.exe"" 2>$null
            Start-Sleep -Seconds 3
            if (-not (Get-Process -Name explorer -ErrorAction SilentlyContinue)) { Start-Process ""$env:windir\explorer.exe"" }
        }
        Write-Host '     Explorateur relance.'
    }
    if (Test-Path -LiteralPath $state) {
        foreach ($n in (Get-Content -LiteralPath $state)) { if ($n) { Start-Service -Name $n -ErrorAction SilentlyContinue } }
        Remove-Item -LiteralPath $state -ErrorAction SilentlyContinue
        Write-Host '     Services relances.'
    }
  }
  'wait' {
    Start-Sleep -Seconds 2
    while (Game-Running) { Start-Sleep -Seconds 2 }
  }
  'discord' {
    Add-Type -Namespace W -Name Trim -MemberDefinition '[DllImport(""psapi.dll"")] public static extern bool EmptyWorkingSet(IntPtr h);'
    $seen = $false; $t0 = Get-Date
    while (-not (Test-Path -LiteralPath $fin)) {
        Get-Process -Name Discord -ErrorAction SilentlyContinue | ForEach-Object { try { [void][W.Trim]::EmptyWorkingSet($_.Handle) } catch {} }
        for ($i = 0; $i -lt 30; $i++) {
            if (Test-Path -LiteralPath $fin) { break }
            if (Game-Running) { $seen = $true }
            elseif ($seen -or ((Get-Date) - $t0).TotalMinutes -gt 15) { exit }
            Start-Sleep -Seconds 1
        }
    }
  }
}
");
            return p.ToString();
        }
    }

    // ------------------------------------------------------------------------
    // Téléchargement des DLL des constructeurs, vérifiées par SHA-256.
    // Adresses et empreintes reprises du lanceur d'AMER (GPL v3).
    // ------------------------------------------------------------------------
    static class Downloader
    {
        private sealed class Item
        {
            public string Source, SubDir, FileName, Sha256;
            public Item(string source, string subDir, string fileName, string sha) { Source = source; SubDir = subDir; FileName = fileName; Sha256 = sha; }
        }

        private const string DlssBase = "https://github.com/NVIDIA/DLSS/raw/9981c6350dc58c0ce21f024fd65e31e851c31689";
        private const string FsrBase = "https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/raw/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX";
        private const string StreamlineUrl = "https://github.com/NVIDIA-RTX/Streamline/releases/download/v2.14.16/streamline-sdk-v2.14.16.zip";
        private const string StreamlineZipSha = "32041E51DB0CAB709A271B72A352281B690C2ABBD669A827809401A5DD23956B";
        private const string MfgUrl = "https://github.com/dashdogy/MFG-Unlocker/releases/download/v1.7.3/MFGUnlocker-v1.7.3.zip";
        private const string MfgZipSha = "004A22747FD00AA0EA906B5D9A6F2F7EF35578631B7F3849DA73CBA811CD1222";

        private static readonly Item[] Dlss =
        {
            new Item(DlssBase + "/lib/Windows_x86_64/rel/nvngx_dlss.dll", @"bin\dlss", "nvngx_dlss.dll", "D00B5B0AB29C3CA101B70C3A5ECB3A01B7EF33766A3383A28A18623083E6123E"),
            new Item(DlssBase + "/LICENSE.txt", @"bin\dlss", "LICENSE.txt", "D4216E39EBEF5F9B50A6712EBB37BEEB5379862A67733A9999C651F21592AAF0")
        };

        private static readonly Item[] Fsr =
        {
            new Item(FsrBase + "/signedbin/amd_fidelityfx_loader_dx12.dll", @"bin\fsr", "amd_fidelityfx_loader_dx12.dll", "E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB"),
            new Item(FsrBase + "/signedbin/amd_fidelityfx_upscaler_dx12.dll", @"bin\fsr", "amd_fidelityfx_upscaler_dx12.dll", "AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE"),
            new Item(FsrBase + "/signedbin/amd_fidelityfx_framegeneration_dx12.dll", @"bin\fsr", "amd_fidelityfx_framegeneration_dx12.dll", "E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6"),
            new Item(FsrBase + "/docs/license.md", @"bin\fsr", "LICENSE.md", "32357259B965D6A8001E9E508BA60EDA6034027C5923A7D226FFBAFF813C2BFB")
        };

        // Entrées de l'archive Streamline.
        private static readonly Item[] Streamline =
        {
            new Item("bin/x64/nvngx_dlssg.dll", @"bin\dlss", "nvngx_dlssg.dll", "8D59D49B36410DD6B62FEF2503A5871D347415BD85D943FA0848563A95DD50C7"),
            new Item("bin/x64/sl.interposer.dll", @"bin\streamline", "sl.interposer.dll", "B1D7395AEBD7B9722841D64DCF7433680020B6A8E421F851C16D5BA0C2182EDF"),
            new Item("bin/x64/sl.common.dll", @"bin\streamline", "sl.common.dll", "38EEA3B4209AFC455636EA372B5933D65FCC13BECEC6C84D101DCFC4D8648F75"),
            new Item("bin/x64/sl.dlss_g.dll", @"bin\streamline", "sl.dlss_g.dll", "3ED9538DF724993BEA8A050195A6A78B9C8C8A566D5B05ADE477AAB3C390E90F"),
            new Item("bin/x64/sl.reflex.dll", @"bin\streamline", "sl.reflex.dll", "443577E869352436FF7EC8F4D9C90418D3E95368436CE219261E0F4F07A38122"),
            new Item("bin/x64/sl.pcl.dll", @"bin\streamline", "sl.pcl.dll", "5698C38E722318681F215C9FE68E45B9BEDD51378ACC699D8EEE26E961E57770"),
            new Item("license.txt", @"bin\streamline", "license.txt", "7B6F23E7D6F3AD6292F9308D2B42CDC3D82AE4E9B2ABB55F230279D83BEDD43D")
        };

        private static readonly Item[] Mfg =
        {
            new Item("MFGUnlocker.dll", @"bin\mfg", "winmm.dll", "AE31D1D40AD47C017E7A61C94B40EE828475EBC544BF4A84711C70B7FA46DB7C")
        };

        public static void Install(string root, bool dlss, bool streamline, bool fsr, bool mfg, Action<int, string> report)
        {
            ServicePointManager.SecurityProtocol |= (SecurityProtocolType)3072; // TLS 1.2

            List<Item> direct = new List<Item>();
            if (dlss) direct.AddRange(Dlss.Where(i => !Matches(root, i)));
            if (fsr) direct.AddRange(Fsr.Where(i => !Matches(root, i)));
            List<Item> sl = streamline ? Streamline.Where(i => !Matches(root, i)).ToList() : new List<Item>();
            // MFG Unlocker : un MFGUnlocker.dll déjà posé à la main suffit.
            bool mfgPresent = File.Exists(Path.Combine(root, @"bin\mfg\MFGUnlocker.dll")) || File.Exists(Path.Combine(root, @"bin\mfg\winmm.dll"));
            List<Item> mf = mfg && !mfgPresent ? Mfg.Where(i => !Matches(root, i)).ToList() : new List<Item>();

            int steps = direct.Count + (sl.Count > 0 ? 1 : 0) + (mf.Count > 0 ? 1 : 0);
            if (steps == 0) { report(100, L.T("Fichiers vérifiés.", "Files verified.")); return; }

            int step = 0;
            foreach (Item i in direct)
            {
                string dst = Target(root, i);
                string tmp = dst + ".download.tmp";
                int cur = step;
                try
                {
                    Download(i.Source, tmp, i.Sha256, (p, txt) => report(Pct(cur, p, steps), i.FileName + " " + txt));
                    Replace(tmp, dst);
                }
                catch (Exception)
                {
                    // Un texte de licence introuvable ou modifié en ligne n'empêche pas de jouer.
                    if (!IsLicense(i)) throw;
                }
                finally { SafeDelete(tmp); }
                step++;
            }
            if (sl.Count > 0) { FromZip(root, StreamlineUrl, StreamlineZipSha, sl, "Streamline", step, steps, report); step++; }
            if (mf.Count > 0) { FromZip(root, MfgUrl, MfgZipSha, mf, "MFG Unlocker", step, steps, report); }
            report(100, L.T("Fichiers vérifiés.", "Files verified."));
        }

        private static bool IsLicense(Item i)
        {
            return i.FileName.StartsWith("LICENSE", StringComparison.OrdinalIgnoreCase);
        }

                private static int Pct(int step, int p, int steps) { return (int)Math.Round((step + p / 100.0) / steps * 100.0); }

        private static string Target(string root, Item i)
        {
            string dir = Path.Combine(root, i.SubDir);
            Directory.CreateDirectory(dir);
            return Path.Combine(dir, i.FileName);
        }

        private static bool Matches(string root, Item i)
        {
            string p = Path.Combine(root, Path.Combine(i.SubDir, i.FileName));
            if (!File.Exists(p)) return false;
            if (IsLicense(i)) return true;
            try { return string.Equals(Sha256(p), i.Sha256, StringComparison.OrdinalIgnoreCase); } catch { return false; }
        }

        private static void FromZip(string root, string url, string zipSha, List<Item> items, string label, int step, int steps, Action<int, string> report)
        {
            string tmpZip = Path.Combine(Path.GetTempPath(), "amertune-" + Guid.NewGuid().ToString("N") + ".zip");
            try
            {
                Download(url, tmpZip, zipSha, (p, txt) => report(Pct(step, p, steps), label + " " + txt));
                using (ZipArchive zip = ZipFile.OpenRead(tmpZip))
                {
                    foreach (Item i in items)
                    {
                        // Le fichier au chemin exact, sinon le moins profond : une archive peut contenir
                        // plusieurs license.txt dans des sous-dossiers.
                        ZipArchiveEntry entry = zip.Entries
                            .Where(e =>
                            {
                                string n = e.FullName.Replace('\\', '/');
                                return string.Equals(n, i.Source, StringComparison.OrdinalIgnoreCase) || n.EndsWith("/" + i.Source, StringComparison.OrdinalIgnoreCase);
                            })
                            .OrderBy(e => e.FullName.Replace('\\', '/').Count(c => c == '/'))
                            .FirstOrDefault();
                        if (entry == null)
                        {
                            if (IsLicense(i)) continue;
                            throw new InvalidDataException(L.T("Fichier absent de l'archive : ", "Missing archive entry: ") + i.Source);
                        }
                        string dst = Target(root, i);
                        string tmp = dst + ".extract.tmp";
                        try
                        {
                            entry.ExtractToFile(tmp, true);
                            if (!string.Equals(Sha256(tmp), i.Sha256, StringComparison.OrdinalIgnoreCase))
                            {
                                // Un texte de licence qui diffère n'empêche pas de jouer : on le garde quand même.
                                if (!IsLicense(i)) throw new InvalidDataException("SHA-256 : " + i.FileName);
                            }
                            Replace(tmp, dst);
                        }
                        finally { SafeDelete(tmp); }
                    }
                }
            }
            finally { SafeDelete(tmpZip); }
        }

        internal static void Download(string url, string dest, string sha, Action<int, string> progress)
        {
            HttpWebRequest req = (HttpWebRequest)WebRequest.Create(url);
            req.UserAgent = "Amertune-Launcher/1.0";
            req.AllowAutoRedirect = true;
            req.Timeout = 30000;
            req.ReadWriteTimeout = 30000;
            using (HttpWebResponse resp = (HttpWebResponse)req.GetResponse())
            using (Stream input = resp.GetResponseStream())
            using (FileStream output = new FileStream(dest, FileMode.Create, FileAccess.Write, FileShare.None, 65536))
            {
                long total = resp.ContentLength, got = 0;
                byte[] buf = new byte[65536];
                int read, last = -1;
                while ((read = input.Read(buf, 0, buf.Length)) > 0)
                {
                    output.Write(buf, 0, read);
                    got += read;
                    int pct = total > 0 ? (int)Math.Min(99, got * 100L / total) : 50;
                    if (pct != last)
                    {
                        last = pct;
                        progress(pct, string.Format(CultureInfo.InvariantCulture, "({0:F1} Mo)", got / 1048576.0));
                    }
                }
            }
            if (sha != null && !string.Equals(Sha256(dest), sha, StringComparison.OrdinalIgnoreCase))
                throw new InvalidDataException(L.T("Empreinte SHA-256 incorrecte : ", "SHA-256 mismatch: ") + Path.GetFileName(url));
        }

        internal static string Sha256(string path)
        {
            using (SHA256 h = SHA256.Create())
            using (FileStream fs = File.OpenRead(path))
                return BitConverter.ToString(h.ComputeHash(fs)).Replace("-", "");
        }

        private static void Replace(string tmp, string dst)
        {
            if (File.Exists(dst)) File.Delete(dst);
            File.Move(tmp, dst);
        }

        private static void SafeDelete(string p) { try { if (File.Exists(p)) File.Delete(p); } catch { } }
    }
}
