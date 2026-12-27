// Les variables que le lanceur donne au natif : les mêmes pour la question (native-status), la préparation (native-setup) et
// la partie (run), quels que soient les réglages. Une seule de différence peut changer le convertisseur de shaders et tout faire
// préparer de nouveau. Se lance par native-env.ps1. Cet exe joue aussi le programme natif : il note ce qu'il a reçu et, avec
// l'exe natif d'une version (AMERTUNE_VRAI_NATIF), l'identité du convertisseur sous ces variables.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Windows.Forms;

namespace Amertune
{
    static class NativeEnvTest
    {
        private static int _good, _bad;
        private static string _root, _game;

        private static void Ok(bool c, string what) { if (c) _good++; else _bad++; Console.WriteLine((c ? "ok   " : "BAD  ") + what); }

        private static int Fake(string[] a)
        {
            string root = Path.GetDirectoryName(Path.GetDirectoryName(Application.ExecutablePath));
            string real = Environment.GetEnvironmentVariable("AMERTUNE_VRAI_NATIF"), by = "";
            if (!string.IsNullOrEmpty(real))
                using (Process p = Process.Start(new ProcessStartInfo(real, "native-by nvidia-32+half") { UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true }))
                {
                    by = p.StandardOutput.ReadToEnd().Split('\n').Select(l => l.Trim()).FirstOrDefault(l => l.StartsWith("made by: ")) ?? "muet";
                    p.WaitForExit();
                }
            IEnumerable<string> env = Environment.GetEnvironmentVariables().Cast<DictionaryEntry>().Where(k => ((string)k.Key).StartsWith("LARP_", StringComparison.OrdinalIgnoreCase))
                .Select(k => k.Key + "=" + k.Value).OrderBy(l => l, StringComparer.Ordinal);
            File.WriteAllLines(Path.Combine(root, "recu-" + a[0] + ".txt"), new[] { by }.Concat(env).ToArray());
            if (a[0] == "native-status") Console.WriteLine("{\"v\":1,\"state\":\"ready\",\"reason\":\"\",\"playable\":true,\"running\":false,\"carries_list\":false,\"detail\":\"\"}");
            return 0;
        }

        private static string[] Got(string what)
        {
            string f = Path.Combine(_root, "recu-" + what + ".txt");
            string[] l = File.Exists(f) ? File.ReadAllLines(f) : new string[0];
            File.Delete(f);
            return l;
        }

        /// Les trois appels sous ces réglages ; rend l'identité du convertisseur.
        private static string Three(string name, string ini, string extra)
        {
            File.WriteAllText(Path.Combine(_root, "amertune-launcher.ini"), "mode = native\r\nask_report = 0\r\n" + ini.Replace(";", "\r\n") + "\r\n");
            string e = Path.Combine(_root, "amertune-env.ini");
            if (extra == null) File.Delete(e); else File.WriteAllText(e, extra);
            bool ready = Native.Status(_root, _game).Ready;
            NativeSetup z = NativeSetup.Start(_root, _game);
            for (int i = 0; i < 100 && !z.Poll(); i++) System.Threading.Thread.Sleep(50);
            List<string> args;
            Native.Run(_root, Native.Block(_root, _game, out args), args);
            string[] s = Got("native-status"), p = Got("native-setup"), r = Got("run");
            Ok(ready && s.Length > 20 && s.SequenceEqual(p) && s.SequenceEqual(r), name + " : " + s.Length + " lignes, les mêmes aux trois appels" + (s.Length > 0 ? " " + s[0] : ""));
            Ok(!s.Concat(p).Concat(r).Any(l => Native.Converter.Contains(l.Split('=')[0], StringComparer.OrdinalIgnoreCase)), name + " : sans variable du convertisseur");
            return s.Length > 0 ? s[0] : "";
        }

        [STAThread]
        private static int Main(string[] a)
        {
            if (Path.GetFileName(Application.ExecutablePath).StartsWith("amertune-native")) return Fake(a);
            if (a.Length > 0 && a[0] == NativeStart.Option) return NativeStart.Run(LauncherForm.FindRoot());
            _root = LauncherForm.FindRoot();
            _game = Path.Combine(_root, "Jeu");
            Gpu.Detect();
            Environment.SetEnvironmentVariable("LARP_HOST_FLOAT", "1"); // venu de l'extérieur : ne doit pas passer
            string first = Three("réglages par défaut", "", null);
            foreach (string ini in new[] {
                "console = series-x", "upscaler = off", "upscaler = fsr;scale = 0.5", "upscaler = dlss;scale = 0.77;sharpening = 7",
                "frame_generation = 2x", "frame_generation = 3x", "frame_generation = 4x", "vram_lock = 6", "vram_lock = 8", "vram_lock = off",
                "skip_intro = 1", "resolution = 1920x1080", "owns_dlc = 1", "cpu = x86-64-v3" })
                Ok(Three(ini, ini, null) == first, ini + " : même convertisseur que par défaut");
            Ok(Three("amertune-env.ini avec LARP_HOST_FLOAT", "", "LARP_HOST_FLOAT=1\r\nlarp_host_float=1\r\n") == first, "amertune-env.ini avec LARP_HOST_FLOAT : même convertisseur");
            // Chacune des variables qui changent le convertisseur, posée par le joueur : aucune ne passe, et c'est dit.
            Ok(Three("amertune-env.ini avec les " + Native.Converter.Length + " variables du convertisseur", "", string.Join("\r\n", Native.Converter.Select(k => k + "=1").ToArray())) == first, "les " + Native.Converter.Length + " variables du convertisseur : aucune ne passe");
            string note = Path.Combine(_root, @"logs\natif-lanceur.log");
            Ok(File.Exists(note) && File.ReadAllText(note).Contains("LARP_KILLS_GO_ON"), "ce qui n'est pas transmis est écrit dans natif-lanceur.log");
            // Le départ entier, celui du bouton Jouer et du raccourci.
            File.Delete(Path.Combine(_root, "amertune-env.ini"));
            File.WriteAllText(Path.Combine(_root, "amertune-launcher.ini"), "mode = native\r\nupscaler = off\r\nframe_generation = off\r\nask_report = 0\r\n");
            using (Process p = Process.Start(new ProcessStartInfo(Application.ExecutablePath, NativeStart.Option) { UseShellExecute = false }))
            {
                bool ended = p.WaitForExit(20000);
                if (!ended) p.Kill();
                string[] s = Got("native-status"), r = Got("run");
                Ok(ended && p.ExitCode == 0 && s.Length > 20 && s.SequenceEqual(r) && r[0] == first, "départ " + NativeStart.Option + " : mêmes variables que la question, même convertisseur");
            }
            // Le classique garde le sien.
            Dictionary<string, string> env;
            List<string> args2;
            LauncherForm.BuildCommand(_root, new Config(), Path.Combine(_root, @"bin\larp.exe"), _game, "off", out env, out args2);
            Ok(env.ContainsKey("LARP_HOST_FLOAT") && env["LARP_HOST_FLOAT"] == "1", "le classique garde LARP_HOST_FLOAT=1");
            Console.WriteLine(_good + " bons, " + _bad + " mauvais");
            return _bad;
        }
    }
}
