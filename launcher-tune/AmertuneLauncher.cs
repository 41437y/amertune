// ============================================================================
// AmertuneLauncher.cs - lanceur léger d'amertune (fork d'AMER), par 41437.
// WinForms .NET Framework 4.8, un seul fichier, compilé par le csc.exe livré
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
//    Defender, plan d'alimentation, intro, lancement direct) ;
//  - variables en plus dans amertune-env.ini (NOM=valeur, une par ligne) ;
//  - compilation des shaders sans afficher le jeu (LARP_PRELOAD, comme AMER) ;
//  - se ferme dès que la fenêtre du jeu apparaît.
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
        static void Main()
        {
            AppDomain.CurrentDomain.UnhandledException += (s, e) => Crash(e.ExceptionObject as Exception);
            Application.ThreadException += (s, e) => Crash(e.Exception);
            Application.SetUnhandledExceptionMode(UnhandledExceptionMode.CatchException);
            try { SetProcessDPIAware(); } catch { }
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            try { Application.Run(new LauncherForm()); }
            catch (Exception ex) { Crash(ex); }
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
        }
    }

    // ------------------------------------------------------------------------
    // Réglages du lanceur (amertune-launcher.ini à côté du lanceur)
    // ------------------------------------------------------------------------
    sealed class Config
    {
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
        // Raccourci de lancement
        public string CutApps = "gamebar,xboxapp,widgets,phonelink,onedrive,edge,winupdate,search,telemetry";
        public bool TrimDiscord = true, Defender = false, PowerPlan = true, Bypass = true;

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
                        case "cut_apps": c.CutApps = v; break;
                        case "trim_discord": c.TrimDiscord = v == "1"; break;
                        case "defender_off": c.Defender = v == "1"; break;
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
                sb.AppendLine("cut_apps = " + CutApps);
                sb.AppendLine("trim_discord = " + (TrimDiscord ? "1" : "0"));
                sb.AppendLine("defender_off = " + (Defender ? "1" : "0"));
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

        private static void CheckMemory(List<Item> items)
        {
            MEMORYSTATUSEX m = new MEMORYSTATUSEX { dwLength = (uint)Marshal.SizeOf(typeof(MEMORYSTATUSEX)) };
            if (!GlobalMemoryStatusEx(ref m) || m.ullTotalPhys == 0) return;
            ulong ram = m.ullTotalPhys;
            // 16 Go installés en font un peu moins pour Windows.
            if (ram >= 15 * GiB)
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

        /// La date du pilote de la carte retenue, d'après le registre des cartes d'affichage.
        private static bool DriverDate(out DateTime date)
        {
            date = DateTime.MinValue;
            using (RegistryKey cls = Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}"))
            {
                if (cls == null) return false;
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
                            string text = (k.GetValue("DriverDate") as string) ?? "";
                            if (DateTime.TryParseExact(text, new[] { "M-d-yyyy", "MM-dd-yyyy" }, CultureInfo.InvariantCulture, DateTimeStyles.None, out date)) return true;
                        }
                    }
                    catch { }
                }
            }
            return false;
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
            int size = Gpu.VramBytes > 9200UL << 20 ? 2048 : 1024;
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
            DriveInfo d = new DriveInfo(Path.GetPathRoot(Path.GetFullPath(root)));
            if (!d.IsReady) return;
            ulong free = (ulong)d.AvailableFreeSpace;
            if (free < 5 * GiB)
                items.Add(new Item(Warn, string.Format(L.T("Plus que {0} libres sur {1} : le cache des shaders et les sauvegardes ont besoin de place.", "Only {0} free on {1}: the shader cache and saves need room."), Go(free), d.Name), null));
            else
                items.Add(new Item(Ok, string.Format(L.T("Espace libre sur {0} : {1}", "Free space on {0}: {1}"), d.Name, Go(free)), null));
        }
    }

    // ------------------------------------------------------------------------
    // Fenêtre principale
    // ------------------------------------------------------------------------
    sealed class LauncherForm : Form
    {
        // Application Discord Amertune (portail développeur de Discord) : vide = pas de statut.
        private static readonly string DiscordAppId = "1584971771889717454";
        private readonly string _root;
        private readonly string _cfgPath;
        private readonly Config _cfg;
        private bool _loading = true;

        private TextBox _txtGame;
        private Button _btnUpdate;
        private Updater.Release _latest;
        private Label _lblGameState, _lblCpu, _lblExe, _lblGpu, _lblSharp, _lblStatus;
        private ComboBox _cbCpu, _cbUpscaler, _cbScale, _cbFrameGen;
        private RadioButton _rbSeriesS, _rbSeriesX;
        private TrackBar _tbSharp;
        private CheckBox _chk6, _chk8, _chkIntro, _chkDlc;
        private ComboBox _cbRes;
        private static readonly string[] Resolutions = { "native", "3840x2160", "2560x1440", "1920x1080", "1600x900", "1366x768", "1280x720" };
        private Button _btnPlay, _btnShortcut;
        private CheckBox _chkLauncherOnly;
        private bool _ready;
        private ProgressBar _progress;

        // Compilation des shaders (LARP_PRELOAD) : le jeu tourne caché, sans qu'on y joue.
        private Button _btnShaders;
        private Label _lblShaders;
        private Process _preload;
        private System.Windows.Forms.Timer _hideTimer;
        private StreamWriter _preloadLog;
        private readonly object _preloadLock = new object();
        private long _preloadTotal;
        private bool _playAfterPreload, _preloadStopped;
        // Le jeu a écrit « preload done » : la compilation est allée au bout, même si sa
        // fermeture renvoie ensuite un autre code (Streamline peut la faire finir en -1).
        private volatile bool _preloadDone;

        private static readonly string[] Scales = { "1.00", "0.77", "0.667", "0.58", "0.50", "0.333" };

        public LauncherForm()
        {
            _root = FindRoot();
            _cfgPath = Path.Combine(_root, "amertune-launcher.ini");
            Cpu.Detect();
            Gpu.Detect();
            _cfg = Config.Load(_cfgPath);
            if (_cfg.VramLock == "") _cfg.VramLock = Gpu.RecommendedVramLock();
            if (_cfg.Upscaler == "") _cfg.Upscaler = Gpu.IsNvidia ? "dlss" : "fsr";
            if (!Gpu.IsNvidia && _cfg.Upscaler == "dlss") _cfg.Upscaler = "fsr";

            BuildUi();
            LoadIntoUi();
            _loading = false;
            RefreshState();
            Updater.CleanupOld();
            Shown += (s, e) => { ResetAmdCacheOnce(); ShowRequirements(true); CheckForUpdate(); };
            FormClosing += (s, e) => { _playAfterPreload = false; StopPreload(); };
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
                MessageBox.Show(this, sb.ToString(), L.T("Amertune - vérification du PC", "Amertune - PC check"), MessageBoxButtons.OK, icon);
                return;
            }
            sb.AppendLine().AppendLine().Append(fix.Fix != null ? L.T("Le corriger maintenant ?", "Fix it now?") : L.T("Ouvrir de quoi le corriger ?", "Open what fixes it?"));
            if (MessageBox.Show(this, sb.ToString(), L.T("Amertune - vérification du PC", "Amertune - PC check"), MessageBoxButtons.YesNo, icon) != DialogResult.Yes) return;
            try
            {
                if (fix.Fix != null) { fix.Fix(); ShowRequirements(false); }
                else Process.Start(new ProcessStartInfo(fix.Url) { UseShellExecute = true });
            }
            catch (System.ComponentModel.Win32Exception ex)
            {
                // 1223 : la demande de droits administrateur a été refusée.
                if (ex.NativeErrorCode != 1223) MessageBox.Show(this, L.T("Ouverture impossible :\n", "Could not open it:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
            catch (Exception ex) { MessageBox.Show(this, L.T("Ouverture impossible :\n", "Could not open it:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error); }
        }

        /// Le dossier d'AMER : celui du lanceur, ou son parent s'il est rangé dans un sous-dossier.
        private static string FindRoot()
        {
            string dir = AppDomain.CurrentDomain.BaseDirectory.TrimEnd(new[] { '\\' });
            if (Directory.Exists(Path.Combine(dir, "bin"))) return dir;
            DirectoryInfo parent = Directory.GetParent(dir);
            if (parent != null && Directory.Exists(Path.Combine(parent.FullName, "bin"))) return parent.FullName;
            return dir;
        }

        // ---------------- Interface ----------------

        private void BuildUi()
        {
            Text = "Amertune";
            FormBorderStyle = FormBorderStyle.FixedSingle;
            MaximizeBox = false;
            StartPosition = FormStartPosition.CenterScreen;
            AutoScaleMode = AutoScaleMode.Dpi;
            Font = new Font("Segoe UI", 9f);
            try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { }

            TableLayoutPanel main = new TableLayoutPanel
            {
                Dock = DockStyle.Fill, ColumnCount = 1, Padding = new Padding(12), AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink
            };
            Controls.Add(main);

            // En-tête
            Label title = new Label { Text = "Amertune", Font = new Font("Segoe UI", 16f, FontStyle.Bold), AutoSize = true };
            Label by = new Label { Text = L.T("fork d'AMER, par 41437", "AMER fork, by 41437"), ForeColor = SystemColors.GrayText, AutoSize = true, Margin = new Padding(3, 0, 3, 8) };
            main.Controls.Add(title);
            main.Controls.Add(by);
            Button check = new Button
            {
                Text = L.T("VÉRIFIER MON PC", "CHECK MY PC"), Font = new Font("Segoe UI", 10f, FontStyle.Bold),
                Height = 34, Anchor = AnchorStyles.Left | AnchorStyles.Right, BackColor = Color.FromArgb(207, 226, 255),
                FlatStyle = FlatStyle.Flat, Margin = new Padding(3, 0, 3, 10)
            };
            check.FlatAppearance.BorderColor = Color.FromArgb(66, 133, 244);
            check.Click += (s, e) => ShowRequirements(false);
            main.Controls.Add(check);
            _btnUpdate = new Button { AutoSize = true, Visible = false, Anchor = AnchorStyles.Left | AnchorStyles.Right, BackColor = Color.FromArgb(255, 236, 179), Margin = new Padding(3, 0, 3, 8) };
            _btnUpdate.Click += (s, e) => RunUpdate();
            main.Controls.Add(_btnUpdate);

            // Jeu
            GroupBox gGame = Group(L.T("Jeu", "Game"));
            TableLayoutPanel tGame = Grid(2);
            _txtGame = new TextBox { ReadOnly = true, Width = 360, Anchor = AnchorStyles.Left | AnchorStyles.Right };
            Button btnBrowse = new Button { Text = L.T("Parcourir…", "Browse…"), AutoSize = true };
            btnBrowse.Click += (s, e) => BrowseGame();
            _lblGameState = new Label { AutoSize = true };
            tGame.Controls.Add(_txtGame, 0, 0);
            tGame.Controls.Add(btnBrowse, 1, 0);
            tGame.Controls.Add(_lblGameState, 0, 1);
            tGame.SetColumnSpan(_lblGameState, 2);
            gGame.Controls.Add(tGame);
            main.Controls.Add(gGame);

            // Processeur
            GroupBox gCpu = Group(L.T("Processeur", "Processor"));
            TableLayoutPanel tCpu = Grid(2);
            _lblCpu = new Label { AutoSize = true };
            _cbCpu = new ComboBox { DropDownStyle = ComboBoxStyle.DropDownList, Width = 360 };
            _cbCpu.Items.Add(L.T("Automatique", "Automatic"));
            foreach (CpuFamily f in Cpu.Families) _cbCpu.Items.Add(f);
            _cbCpu.SelectedIndexChanged += (s, e) => Changed();
            _lblExe = new Label { AutoSize = true };
            tCpu.Controls.Add(_lblCpu, 0, 0); tCpu.SetColumnSpan(_lblCpu, 2);
            tCpu.Controls.Add(_cbCpu, 0, 1); tCpu.SetColumnSpan(_cbCpu, 2);
            tCpu.Controls.Add(_lblExe, 0, 2); tCpu.SetColumnSpan(_lblExe, 2);
            gCpu.Controls.Add(tCpu);
            main.Controls.Add(gCpu);

            // Image
            GroupBox gPic = Group(L.T("Réglages rapides", "Quick settings"));
            TableLayoutPanel tPic = Grid(2);
            FlowLayoutPanel consoleRow = new FlowLayoutPanel { AutoSize = true, Margin = Padding.Empty };
            _rbSeriesS = new RadioButton { Text = "Series S", AutoSize = true };
            _rbSeriesX = new RadioButton { Text = "Series X", AutoSize = true };
            _rbSeriesS.CheckedChanged += (s, e) => Changed();
            consoleRow.Controls.Add(_rbSeriesS);
            consoleRow.Controls.Add(_rbSeriesX);
            Row(tPic, L.T("Version", "Version"), consoleRow);

            Rectangle scrB = Screen.PrimaryScreen.Bounds;
            _cbRes = Combo(Resolutions.Select(r => r == "native"
                ? string.Format(CultureInfo.InvariantCulture, L.T("Native de l'écran ({0}x{1})", "Screen native ({0}x{1})"), scrB.Width, scrB.Height)
                : r).ToArray());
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

            FlowLayoutPanel sharpRow = new FlowLayoutPanel { AutoSize = true, Margin = Padding.Empty };
            _tbSharp = new TrackBar { Minimum = 0, Maximum = 10, TickFrequency = 1, Width = 200, AutoSize = false, Height = 30 };
            _lblSharp = new Label { AutoSize = true, Margin = new Padding(3, 6, 3, 0) };
            _tbSharp.ValueChanged += (s, e) => { _lblSharp.Text = SharpText(); Changed(); };
            sharpRow.Controls.Add(_tbSharp);
            sharpRow.Controls.Add(_lblSharp);
            Row(tPic, L.T("Netteté", "Sharpening"), sharpRow);

            _cbFrameGen = Combo(new[] { L.T("Désactivée", "Off"), "x2", "x3", "x4" });
            Row(tPic, L.T("Génération d'images", "Frame generation"), _cbFrameGen);
            _chkIntro = new CheckBox { Text = L.T("Passer l'intro", "Skip the intro"), AutoSize = true };
            _chkIntro.CheckedChanged += (s, e) => Changed();
            Row(tPic, L.T("Intro", "Intro"), _chkIntro);
            _chkDlc = new CheckBox { Text = L.T("Je possède toutes les extensions (DLC) du jeu", "I own all the game's add-ons (DLC)"), AutoSize = true };
            _chkDlc.CheckedChanged += (s, e) => Changed();
            Row(tPic, L.T("Extensions", "Add-ons"), _chkDlc);
            gPic.Controls.Add(tPic);
            main.Controls.Add(gPic);

            // Mémoire vidéo
            GroupBox gVram = Group(L.T("Mémoire vidéo", "Video memory"));
            TableLayoutPanel tVram = Grid(1);
            _lblGpu = new Label { AutoSize = true };
            _chk6 = new CheckBox { Text = L.T("Verrou 6 Go : Tier A, interface en demi-résolution", "6 GB lock: Tier A, half-resolution UI"), AutoSize = true };
            _chk8 = new CheckBox { Text = L.T("Verrou 8 Go : budget de 6400 Mo, pas de textures gardées", "8 GB lock: 6400 MB budget, no kept textures"), AutoSize = true };
            _chk6.CheckedChanged += (s, e) => { if (_chk6.Checked) _chk8.Checked = false; Changed(); };
            _chk8.CheckedChanged += (s, e) => { if (_chk8.Checked) _chk6.Checked = false; Changed(); };
            tVram.Controls.Add(_lblGpu);
            tVram.Controls.Add(_chk6);
            tVram.Controls.Add(_chk8);
            gVram.Controls.Add(tVram);
            main.Controls.Add(gVram);

            // Shaders
            GroupBox gShaders = Group(L.T("Shaders", "Shaders"));
            TableLayoutPanel tShaders = Grid(1);
            _lblShaders = new Label { AutoSize = true, MaximumSize = new Size(450, 0) };
            _btnShaders = new Button { Text = L.T("Compiler les shaders", "Compile shaders"), AutoSize = true, Anchor = AnchorStyles.Left | AnchorStyles.Right };
            _btnShaders.Click += (s, e) => { if (_preload != null) { _playAfterPreload = false; _preloadStopped = true; StopPreload(); } else CompileShaders(false); };
            tShaders.Controls.Add(_lblShaders);
            tShaders.Controls.Add(_btnShaders);
            gShaders.Controls.Add(tShaders);
            main.Controls.Add(gShaders);

            // Bas
            _progress = new ProgressBar { Width = 460, Height = 8, Visible = false, Anchor = AnchorStyles.Left | AnchorStyles.Right };
            _lblStatus = new Label { AutoSize = true, MaximumSize = new Size(470, 0), Margin = new Padding(3, 6, 3, 6) };
            // Le raccourci est la façon normale de jouer ; Jouer n'apparaît que si on le coche.
            _btnShortcut = new Button
            {
                Text = L.T("CRÉER UN RACCOURCI DE LANCEMENT", "CREATE A LAUNCH SHORTCUT"), Font = new Font("Segoe UI", 12f, FontStyle.Bold),
                Height = 44, Anchor = AnchorStyles.Left | AnchorStyles.Right
            };
            _btnShortcut.Click += (s, e) => OpenShortcutMaker();
            _chkLauncherOnly = new CheckBox
            {
                Text = L.T("Je ne veux pas créer de raccourci, je passe par le lanceur à chaque fois", "I don't want a shortcut, I'll go through the launcher every time"),
                AutoSize = true, Margin = new Padding(3, 6, 3, 3)
            };
            _chkLauncherOnly.CheckedChanged += (s, e) => Changed();
            _btnPlay = new Button { Text = L.T("Jouer", "Play"), AutoSize = true, Anchor = AnchorStyles.Left, Visible = false };
            _btnPlay.Click += (s, e) => Play();
            main.Controls.Add(_progress);
            main.Controls.Add(_lblStatus);
            main.Controls.Add(_btnShortcut);
            main.Controls.Add(_chkLauncherOnly);
            main.Controls.Add(_btnPlay);
            AcceptButton = _btnShortcut;

            AutoSize = true;
            AutoSizeMode = AutoSizeMode.GrowAndShrink;
        }

        private static GroupBox Group(string text)
        {
            return new GroupBox { Text = text, AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, Padding = new Padding(8), Margin = new Padding(3, 3, 3, 8), Anchor = AnchorStyles.Left | AnchorStyles.Right, MinimumSize = new Size(480, 0) };
        }

        private static TableLayoutPanel Grid(int cols)
        {
            return new TableLayoutPanel { ColumnCount = cols, AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, Dock = DockStyle.Fill };
        }

        private ComboBox Combo(string[] items)
        {
            ComboBox cb = new ComboBox { DropDownStyle = ComboBoxStyle.DropDownList, Width = 230 };
            cb.Items.AddRange(items);
            cb.SelectedIndexChanged += (s, e) => Changed();
            return cb;
        }

        private static void Row(TableLayoutPanel t, string label, Control c)
        {
            int r = t.RowCount;
            t.RowCount = r + 1;
            t.Controls.Add(new Label { Text = label, AutoSize = true, Anchor = AnchorStyles.Left, Margin = new Padding(3, 7, 12, 3) }, 0, r);
            t.Controls.Add(c, 1, r);
        }

        private string SharpText()
        {
            return _tbSharp.Value == 0 ? L.T("désactivée", "off") : (_tbSharp.Value / 10.0).ToString("0.0", CultureInfo.InvariantCulture);
        }

        private void LoadIntoUi()
        {
            _txtGame.Text = LoadGameDir();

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
        }

        private string ChosenFamily()
        {
            return _cfg.Cpu == "auto" || Cpu.Find(_cfg.Cpu) == null ? Cpu.Recommended() : _cfg.Cpu;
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
            _lblGameState.ForeColor = ok ? Color.SeaGreen : Color.Firebrick;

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
            if (!Cpu.Supports(fam))
                _lblExe.Text += L.T("\n⚠ Ce processeur ne semble pas compatible avec cette famille.", "\n⚠ This processor does not look compatible with this family.");
            _lblExe.ForeColor = !File.Exists(exe) || !Cpu.Supports(fam) ? Color.Firebrick : SystemColors.ControlText;

            _cbScale.Enabled = _cfg.Upscaler != "off";
            _tbSharp.Enabled = _cfg.Upscaler != "off";
            bool running = _preload != null;
            _ready = ok && File.Exists(exe);
            _btnPlay.Enabled = _ready && !running;
            _btnPlay.Visible = _cfg.LauncherOnly;
            AcceptButton = _cfg.LauncherOnly ? _btnPlay : _btnShortcut;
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
                _lblShaders.ForeColor = warm ? Color.SeaGreen : Color.DarkOrange;
            }
        }

        // ---------------- Dossier du jeu ----------------

        private string LoadGameDir()
        {
            string f = Path.Combine(_root, "game-dir.txt");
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
            using (FolderBrowserDialog d = new FolderBrowserDialog())
            {
                d.Description = L.T("Dossier du jeu (celui qui contient game_scarlett_master.exe)", "Game folder (the one holding game_scarlett_master.exe)");
                d.ShowNewFolderButton = false;
                if (Directory.Exists(_txtGame.Text)) d.SelectedPath = _txtGame.Text;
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
            }
        }

        // ---------------- Lancement ----------------

        private void Play()
        {
            if (_preload != null) return;
            if (!HasWarmCache())
            {
                DialogResult r = MessageBox.Show(this,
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

        /// Vérifie le processeur, télécharge ce qui manque, puis appelle next(exe, jeu, générateur).
        private void Prepare(Action<string, string, string> next)
        {
            string game = _txtGame.Text;
            string fam = ChosenFamily();
            bool fallback;
            string exe = ExeFor(fam, out fallback);

            if (!Cpu.Supports(fam))
            {
                DialogResult r = MessageBox.Show(this,
                    L.T("Ce processeur ne semble pas avoir les instructions de la famille choisie : le jeu risque de planter au démarrage.\n\nLancer quand même ?",
                        "This processor does not seem to have the chosen family's instructions: the game may crash at start.\n\nLaunch anyway?"),
                    "Amertune", MessageBoxButtons.YesNo, MessageBoxIcon.Warning);
                if (r != DialogResult.Yes) return;
            }

            // Ce dont la configuration a besoin.
            bool fg = _cfg.FrameGen != "off";
            string generator = "off";
            if (fg)
            {
                if (Gpu.IsNvidia) generator = "dlss";
                else generator = _cfg.FrameGen == "2x" ? "fsr" : "mvfg";
            }
            bool needDlss = _cfg.Upscaler == "dlss";
            bool needStreamline = generator == "dlss";
            bool needMfg = generator == "dlss" && !Gpu.IsAdaOrNewer;
            bool needFsr = _cfg.Upscaler == "fsr" || generator == "fsr";

            if (needDlss && !Gpu.IsNvidia)
            {
                MessageBox.Show(this, L.T("DLSS demande une carte NVIDIA : choisis FSR.", "DLSS needs an NVIDIA card: pick FSR."), "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Information);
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
                        MessageBox.Show(this, L.T("Téléchargement impossible :\n", "Download failed:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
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
            if (Process.GetProcesses().Any(p => { try { return p.ProcessName.StartsWith("larp", StringComparison.OrdinalIgnoreCase); } catch { return false; } }))
            {
                MessageBox.Show(this, L.T("Ferme le jeu avant de mettre à jour.", "Close the game before updating."), "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Information);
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
                        MessageBox.Show(this, string.Format(L.T("Mise à jour {0} installée. Le lanceur va redémarrer.", "Update {0} installed. The launcher will restart."), r.Tag), "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Information);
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
                        MessageBox.Show(this, L.T("Mise à jour impossible :\n", "Update failed:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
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
                MessageBox.Show(this, L.T("Choisis d'abord le dossier du jeu.", "Pick the game folder first."), "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Information);
                return;
            }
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
                    MessageBox.Show(this, L.T("Raccourci créé sur le Bureau :\n", "Shortcut created on the desktop:\n") + lnk +
                        L.T("\n\nSi tu changes de réglages ici, recrée-le pour qu'il les prenne.", "\n\nIf you change settings here, create it again so it picks them up."),
                        "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Information);
                }
                catch (Exception ex)
                {
                    MessageBox.Show(this, L.T("Création impossible :\n", "Could not create it:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
                }
            });
        }

        private void SetBusy(bool busy, string text)
        {
            _btnPlay.Enabled = !busy && _ready;
            _btnShortcut.Enabled = !busy;
            if (_preload == null) _btnShaders.Enabled = !busy && _ready;
            _progress.Visible = busy;
            _progress.Value = 0;
            _lblStatus.Text = text;
        }

        private void Launch(string exe, string game, string generator)
        {
            Dictionary<string, string> env;
            List<string> args;
            BuildCommand(exe, game, generator, out env, out args);
            SetBusy(true, "");
            LaunchWith(exe, env, args);
        }

        /// Variables et arguments de lancement, d'après les réglages ; sert au lancement et aux .cmd générés.
        internal void BuildCommand(string exe, string game, string generator, out Dictionary<string, string> env, out List<string> args)
        {
            string bin = Path.Combine(_root, "bin");
            foreach (string sub in new[] { "cache", "data", "logs", "mods" })
                Directory.CreateDirectory(Path.Combine(_root, sub));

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
            env["LARP_CACHE_DIR"] = Path.Combine(_root, "cache");
            env["LARP_DATA_DIR"] = Path.Combine(_root, "data");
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
            try { freeGb = new DriveInfo(Path.GetPathRoot(Path.GetFullPath(_root))).AvailableFreeSpace >> 30; } catch { }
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
            args = new List<string> { "run", "\"" + Path.Combine(game, "game_scarlett_master.exe") + "\"", "--console", _cfg.Console, "--execute" };
            if (_cfg.VramLock == "6")
            {
                env["LARP_TIER_A_TUNE"] = "1";
                env["LARP_UI_HALF"] = "1";
            }
            else if (_cfg.VramLock == "8")
            {
                env["LARP_UI_HALF"] = "0";
                env["LARP_KEPT_MIPS_MB"] = "0";
                args.Add("--card-budget");
                args.Add("6400");
            }
            else env["LARP_UI_HALF"] = "0";

            // Image
            env["LARP_DISPLAY_MODE"] = "fullscreen";
            env["LARP_RESOLUTION"] = _cfg.Resolution != "native" && Resolutions.Contains(_cfg.Resolution)
                ? _cfg.Resolution
                : scr.Width.ToString(CultureInfo.InvariantCulture) + "x" + scr.Height.ToString(CultureInfo.InvariantCulture);
            // Extensions : seulement si l'utilisateur dit les posséder (leurs fichiers doivent être dans le dossier du jeu).
            if (_cfg.OwnsDlc) env["LARP_OWNED"] = "9PN4LLBR8RCH,9PLVSSH8849X";
            // Statut Discord (jeu, mission en cours, temps de session) : toujours actif.
            if (DiscordAppId.Length > 0) { env["LARP_DISCORD"] = "1"; env["LARP_DISCORD_APP_ID"] = DiscordAppId; }
            env["LARP_FORCE_AF"] = "8";
            env["LARP_PROMPTS"] = "auto";
            env["LARP_UPSCALER"] = _cfg.Upscaler;
            if (_cfg.Upscaler != "off")
            {
                env["LARP_UPSCALER_SCALE"] = _cfg.Scale;
                env["LARP_SHARPENING"] = (_cfg.Sharpening / 10.0).ToString("0.0", CultureInfo.InvariantCulture);
            }
            env["LARP_FRAME_RATE"] = "60";

            // Génération d'images
            env["LARP_FRAME_GENERATION"] = _cfg.FrameGen;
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
                    if (_cfg.FrameGen != "2x" || !Gpu.IsAdaOrNewer) env["LARP_MFG_UNLOCKER"] = "1";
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
            string extra = Path.Combine(_root, "amertune-env.ini");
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

            if (_cfg.SkipIntro) { args.Add("--"); args.Add("-skipToIIS"); }
        }

        private void LaunchWith(string exe, Dictionary<string, string> env, List<string> args)
        {
            string log = Path.Combine(_root, @"logs\play.log");
            ProcessStartInfo psi = new ProcessStartInfo
            {
                FileName = "cmd.exe",
                Arguments = string.Format("/c \"\"{0}\" {1} > \"{2}\" 2>&1\"", exe, string.Join(" ", args), log),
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
                SetBusy(false, "");
                MessageBox.Show(this, L.T("Lancement impossible :\n", "Launch failed:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
                return;
            }

            _progress.Style = ProgressBarStyle.Marquee;
            _lblStatus.Text = L.T("Lancement… le lanceur se fermera dès que le jeu s'affiche.", "Launching… the launcher closes as soon as the game shows up.");
            WaitForGame(shell, exe, log);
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
                    MessageBox.Show(this,
                        L.T("Le jeu s'est arrêté avant d'afficher sa fenêtre. Fin du journal :\n\n", "The game stopped before showing its window. End of the log:\n\n") + LogTail(log),
                        "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
                    return;
                }
                // Sécurité : au bout de 10 minutes on ferme quand même (compilation des shaders très longue).
                if ((DateTime.Now - start).TotalMinutes > 10 && alive) { timer.Stop(); Close(); }
            };
            timer.Start();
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
        // Après une compilation allée au bout, 85 % suffisent : sur AMD, des pipelines sont
        // laissés de côté exprès (contournements du compilateur amdxc64).
        private const int ReadyAfterCompile = 85;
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
            try { return cov >= ReadyAfterCompile && File.Exists(CompiledMark); }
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
            MergeSeed(Path.Combine(PipelineDir, "drawn-pipelines.txt"), "amer_seed_drawn.txt.gz", 8192);
            MergeSeed(Path.Combine(PipelineDir, "quad-pipelines.txt"), "amer_seed_quad.txt.gz", 4096);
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

        private void CompileShaders(bool playAfter)
        {
            if (_preload != null) return;
            Prepare((exe, game, generator) => StartPreload(exe, game, generator, playAfter));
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
                MessageBox.Show(this, L.T("Lancement impossible :\n", "Launch failed:\n") + ex.Message, "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
                return;
            }

            _btnPlay.Enabled = false;
            _btnShortcut.Enabled = false;
            _btnShaders.Enabled = true;
            _btnShaders.Text = L.T("Arrêter la compilation", "Stop compiling");
            _progress.Visible = true;
            _progress.Style = ProgressBarStyle.Marquee;
            _lblShaders.ForeColor = SystemColors.ControlText;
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
                if (_playAfterPreload) { _playAfterPreload = false; Launch(exe, game, generator); }
            }
            else if (_preloadStopped)
                _lblStatus.Text = L.T("Compilation arrêtée.", "Compiling stopped.");
            else
                MessageBox.Show(this,
                    string.Format(L.T("La compilation s'est arrêtée (code {0}). Fin du journal :\n\n", "Compiling stopped (code {0}). End of the log:\n\n"), code) + LogTail(log),
                    "Amertune", MessageBoxButtons.OK, MessageBoxIcon.Error);
            _playAfterPreload = false;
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
        private static readonly string[] KeepDirs = { "data/", "cache/", "logs/", "mods/" };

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

    sealed class ShortcutDialog : Form
    {
        private readonly Config _cfg;
        private readonly CheckedListBox _list;
        private readonly CheckBox _discord, _defender, _power, _intro, _bypass;

        public ShortcutDialog(Config cfg)
        {
            _cfg = cfg;
            Text = L.T("Raccourci de lancement", "Launch shortcut");
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = MinimizeBox = false;
            StartPosition = FormStartPosition.CenterParent;
            AutoScaleMode = AutoScaleMode.Dpi;
            Font = new Font("Segoe UI", 9f);
            AutoSize = true;
            AutoSizeMode = AutoSizeMode.GrowAndShrink;

            TableLayoutPanel t = new TableLayoutPanel { ColumnCount = 1, AutoSize = true, Padding = new Padding(12), Dock = DockStyle.Fill };
            Controls.Add(t);

            t.Controls.Add(new Label
            {
                Text = L.T("Le raccourci posé sur le Bureau lance un fichier .cmd fait d'après ces choix. Applis à fermer pendant la partie :",
                           "The desktop shortcut runs a .cmd file made from these choices. Apps to close while playing:"),
                AutoSize = true, MaximumSize = new Size(460, 0)
            });
            _list = new CheckedListBox { CheckOnClick = true, Width = 460, Height = 300, IntegralHeight = false };
            HashSet<string> chosen = new HashSet<string>(cfg.CutApps.Split(new[] { ',' }, StringSplitOptions.RemoveEmptyEntries).Select(x => x.Trim()));
            foreach (AppGroup g in AppGroups.All) _list.Items.Add(g, chosen.Contains(g.Id));
            t.Controls.Add(_list);

            FlowLayoutPanel quick = new FlowLayoutPanel { AutoSize = true };
            Button all = new Button { Text = L.T("Tout cocher", "Check all"), AutoSize = true };
            Button none = new Button { Text = L.T("Tout décocher", "Uncheck all"), AutoSize = true };
            all.Click += (s, e) => { for (int i = 0; i < _list.Items.Count; i++) _list.SetItemChecked(i, true); };
            none.Click += (s, e) => { for (int i = 0; i < _list.Items.Count; i++) _list.SetItemChecked(i, false); };
            quick.Controls.Add(all);
            quick.Controls.Add(none);
            t.Controls.Add(quick);

            _discord = Check(t, L.T("Discord : optimisation de l'usage RAM", "Discord: RAM usage optimisation"), cfg.TrimDiscord);
            _power = Check(t, L.T("Plan d'alimentation « Performances élevées »", "\"High performance\" power plan"), cfg.PowerPlan);
            _defender = Check(t, L.T("Microsoft Defender : couper la protection en temps réel pendant la partie", "Microsoft Defender: turn real-time protection off while playing"), cfg.Defender);
            t.Controls.Add(new Label
            {
                Text = L.T("⚠ Ton PC est exposé aux menaces tant que la partie dure. Il faut aussi désactiver « Protection contre les falsifications » dans Sécurité Windows, sinon Windows refuse de couper Defender. Le raccourci sera aussi traité comme un virus par Defender.",
                           "⚠ Your PC is exposed to threats while you play. \"Tamper Protection\" must also be turned off in Windows Security, otherwise Windows refuses to turn Defender off. Defender will also treat the shortcut as a virus."),
                AutoSize = true, MaximumSize = new Size(440, 0), ForeColor = Color.Firebrick, Margin = new Padding(20, 0, 3, 6)
            });
            _intro = Check(t, L.T("Passer l'intro", "Skip the intro"), cfg.SkipIntro);
            _bypass = Check(t, L.T("Lancer le jeu directement, sans ouvrir le lanceur", "Start the game directly, without opening the launcher"), cfg.Bypass);

            t.Controls.Add(new Label
            {
                Text = L.T("Fermer des services demande les droits administrateur : Windows le demandera au lancement. Tout est rétabli à la fermeture du jeu, sauf le plan d'alimentation.",
                           "Closing services needs administrator rights: Windows asks at launch. Everything comes back when the game closes, except the power plan."),
                AutoSize = true, MaximumSize = new Size(460, 0), ForeColor = SystemColors.GrayText, Margin = new Padding(3, 8, 3, 8)
            });

            FlowLayoutPanel buttons = new FlowLayoutPanel { AutoSize = true, FlowDirection = FlowDirection.RightToLeft, Dock = DockStyle.Fill };
            Button ok = new Button { Text = L.T("Créer le raccourci", "Create the shortcut"), AutoSize = true, DialogResult = DialogResult.OK };
            Button cancel = new Button { Text = L.T("Annuler", "Cancel"), AutoSize = true, DialogResult = DialogResult.Cancel };
            buttons.Controls.Add(ok);
            buttons.Controls.Add(cancel);
            t.Controls.Add(buttons);
            AcceptButton = ok;
            CancelButton = cancel;
            ok.Click += (s, e) => Store();
        }

        private static CheckBox Check(TableLayoutPanel t, string text, bool on)
        {
            CheckBox c = new CheckBox { Text = text, Checked = on, AutoSize = true, MaximumSize = new Size(460, 0) };
            t.Controls.Add(c);
            return c;
        }

        private void Store()
        {
            _cfg.CutApps = string.Join(",", _list.CheckedItems.Cast<AppGroup>().Select(g => g.Id).ToArray());
            _cfg.TrimDiscord = _discord.Checked;
            _cfg.PowerPlan = _power.Checked;
            _cfg.Defender = _defender.Checked;
            _cfg.SkipIntro = _intro.Checked;
            _cfg.Bypass = _bypass.Checked;
        }
    }

    static class ShortcutMaker
    {
        private const string CmdName = "amertune-jouer.cmd";
        private const string PsName = "amertune-menage.ps1";

        /// Écrit le .cmd et son script PowerShell à côté du lanceur, puis le raccourci sur le Bureau.
        /// env/args : la commande du jeu quand le .cmd le lance directement, sinon null.
        public static string Write(string root, Config cfg, string exe, Dictionary<string, string> env, List<string> args)
        {
            List<AppGroup> groups = cfg.CutApps.Split(new[] { ',' }, StringSplitOptions.RemoveEmptyEntries)
                .Select(id => AppGroups.Find(id.Trim())).Where(g => g != null).ToList();
            bool cutExplorer = groups.Any(g => g.Id == "explorer");
            bool needsAdmin = groups.Any(g => g.NeedsAdmin) || cfg.Defender;
            bool cleanup = groups.Count > 0;
            bool bypass = env != null && args != null;

            Directory.CreateDirectory(Path.Combine(root, "cache"));
            Directory.CreateDirectory(Path.Combine(root, "logs"));
            UTF8Encoding utf8 = new UTF8Encoding(false);
            File.WriteAllText(Path.Combine(root, PsName), Ps(groups, cutExplorer).Replace("\n", "\r\n"), new UTF8Encoding(true));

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
            if (cfg.Defender)
            {
                b.AppendLine("powershell -NoProfile -Command \"Set-MpPreference -DisableRealtimeMonitoring $true -DisableBehaviorMonitoring $true -DisableIOAVProtection $true -DisableScriptScanning $true\" >nul 2>&1");
                b.AppendLine("echo      Defender : protection en temps reel coupee ^(si la protection contre les falsifications le permet^).");
            }
            if (cfg.TrimDiscord)
            {
                b.AppendLine("start \"\" /b powershell -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"%ROOT%" + PsName + "\" -Mode discord");
                b.AppendLine("echo      Discord : usage RAM optimise.");
            }
            b.AppendLine("echo.");

            if (bypass)
            {
                b.AppendLine("rem ---- Lancement direct, reglages du lanceur au moment de la creation ----");
                b.AppendLine("for /f \"delims==\" %%V in ('set LARP_ 2^>nul') do set \"%%V=\"");
                foreach (var kv in env.OrderBy(k => k.Key, StringComparer.Ordinal))
                    b.AppendLine("set \"" + kv.Key + "=" + Esc(kv.Value) + "\"");
                b.AppendLine("echo      Bon jeu. Journal : %ROOT%logs\\play.log");
                b.AppendLine("\"" + Esc(exe) + "\" " + Esc(string.Join(" ", args)) + " > \"%ROOT%logs\\play.log\" 2>&1");
            }
            else
            {
                b.AppendLine("echo      Lance le jeu depuis le lanceur.");
                b.AppendLine("start \"\" /wait \"%ROOT%" + Path.GetFileName(Application.ExecutablePath) + "\"");
                b.AppendLine("powershell -NoProfile -ExecutionPolicy Bypass -File \"%ROOT%" + PsName + "\" -Mode wait");
            }

            b.AppendLine("echo.");
            b.AppendLine("echo   Jeu ferme. Remise en etat...");
            b.AppendLine("type nul > \"%ROOT%cache\\amertune-fin.flag\"");
            if (cfg.Defender)
                b.AppendLine("powershell -NoProfile -Command \"Set-MpPreference -DisableRealtimeMonitoring $false -DisableBehaviorMonitoring $false -DisableIOAVProtection $false -DisableScriptScanning $false\" >nul 2>&1");
            if (cleanup) b.AppendLine("powershell -NoProfile -ExecutionPolicy Bypass -File \"%ROOT%" + PsName + "\" -Mode restore");
            b.AppendLine("exit /b");

            string cmd = Path.Combine(root, CmdName);
            File.WriteAllText(cmd, b.ToString().Replace("\r\n", "\n").Replace("\n", "\r\n"), utf8);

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
function Game-Running { [bool](Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'larp*' }) }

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
