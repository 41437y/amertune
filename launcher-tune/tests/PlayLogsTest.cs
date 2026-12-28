// Les journaux des parties : les 10 dernières de chaque mode, datées, sans dépasser la place donnée, et les bons dans un
// rapport. Se lance par play-logs.ps1, dans un dossier à lui.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Text;

namespace Amertune
{
    static class PlayLogsTest
    {
        private static int _good, _bad;
        private static string _root, _logs;
        private static readonly DateTime Day = new DateTime(2026, 1, 2, 3, 4, 5, DateTimeKind.Local);

        private static void Ok(bool c, string what) { if (c) _good++; else _bad++; Console.WriteLine((c ? "ok   " : "BAD  ") + what); }
        private static string At(string name) { return Path.Combine(_logs, name); }
        private static void Put(string name, string text, int minute) { File.WriteAllText(At(name), text); File.SetLastWriteTime(At(name), Day.AddMinutes(minute)); }
        private static void Big(string name, long size, int minute)
        {
            using (FileStream f = File.Create(At(name))) f.SetLength(size);
            File.SetLastWriteTime(At(name), Day.AddMinutes(minute));
        }
        private static string[] Names(string pattern) { return Directory.GetFiles(_logs, pattern).Select(Path.GetFileName).OrderBy(n => n, StringComparer.Ordinal).ToArray(); }
        private static void Empty() { foreach (string f in Directory.GetFiles(_logs)) File.Delete(f); }
        private static string[] Read(List<string> files) { return files.Select(f => File.ReadAllText(f)).ToArray(); }

        private static int Main(string[] a)
        {
            _root = a[0];
            _logs = Path.Combine(_root, "logs");
            Directory.CreateDirectory(_logs);
            Directory.CreateDirectory(Path.Combine(_root, @"bin\native"));
            Empty();

            // Quinze parties classiques lancées par le lanceur : la dernière et les neuf d'avant.
            for (int i = 1; i <= 15; i++) { PlayLogs.Rotate(_root, PlayLogs.Classic); Put("play.log", "partie " + i, i); }
            Ok(Names("play*.log").Length == 10 && File.ReadAllText(At("play.log")) == "partie 15", "15 parties classiques : 10 journaux, le dernier dans play.log");
            Ok(Names("play-*.log").First() == "play-2026-01-02_03-10-05.log" && Read(PlayLogs.Recent(_root, PlayLogs.Classic, 20)).SequenceEqual(Enumerable.Range(6, 10).Reverse().Select(i => "partie " + i)), "les plus vieux partent, l'ordre est le bon");

            // Par le raccourci : les vraies lignes du .cmd, puis le lanceur.
            Empty();
            string cmd = Path.Combine(_root, "tourne.cmd");
            File.WriteAllText(cmd, "@echo off\r\nset \"ROOT=%~dp0\"\r\n" + string.Join("\r\n", PlayLogs.RotateLines().ToArray()) + "\r\n", new UTF8Encoding(false));
            for (int i = 1; i <= 12; i++)
            {
                using (Process p = Process.Start(new ProcessStartInfo("cmd.exe", "/d /s /c \"\"" + cmd + "\"\"") { UseShellExecute = false, CreateNoWindow = true })) p.WaitForExit();
                Put("play.log", "partie " + i, i);
                if (i % 3 == 0) PlayLogs.Tidy(_root); // pas à chaque fois : le lanceur peut manquer
            }
            Ok(Read(PlayLogs.Recent(_root, PlayLogs.Classic, 20)).SequenceEqual(Enumerable.Range(3, 10).Reverse().Select(i => "partie " + i)), "12 parties par le raccourci : les 10 dernières");
            Ok(!Names("play-?.log").Any(), "plus de journal numéroté après le passage du lanceur");

            // Le natif : ce qu'il dit au lanceur et le journal du jeu, relance depuis le jeu comprise.
            Empty();
            for (int i = 1; i <= 13; i++) { PlayLogs.Rotate(_root, PlayLogs.NativeRun, PlayLogs.NativeGame); Put("natif.log", "dit " + i, i); Put("natif-jeu-native.log", "jeu " + i, i); }
            Ok(Names("natif-jeu-*.log").Length == 10 && Read(PlayLogs.Recent(_root, PlayLogs.NativeRun, 20)).Length == 10, "13 parties natives : 10 journaux de chaque sorte");
            Put("natif-jeu-native-again2.log", "jeu relancé", 14);
            Ok(File.ReadAllText(PlayLogs.Since(_root, PlayLogs.NativeGame, Day.AddMinutes(12))) == "jeu relancé", "relancé depuis le jeu : c'est ce journal-là le dernier");
            PlayLogs.Tidy(_root);
            Ok(File.Exists(At("natif-jeu-native-again2.log")) && File.Exists(At("natif-jeu-native.log")), "une partie en cours garde son journal");
            Ok(PlayLogs.Since(_root, PlayLogs.NativeGame, Day.AddMinutes(15)) == null && RunEnd.Read(PlayLogs.Since(_root, PlayLogs.NativeGame, Day.AddMinutes(15)), new string[0], 1).How == RunEnd.Kind.Fine, "départ raté : ni le journal d'une partie d'avant, ni une cause inventée");
            PlayLogs.Rotate(_root, PlayLogs.NativeRun, PlayLogs.NativeGame);
            Ok(Read(PlayLogs.Recent(_root, PlayLogs.NativeGame, 2)).SequenceEqual(new[] { "jeu relancé", "jeu 13" }) && !File.Exists(At("natif-jeu-native.log")), "les deux derniers journaux du jeu sont datés");

            // Les fichiers des autres.
            string[] others = { "natif-preparation.log", "natif-jeu.log", "natif-jeu-native-pipelines.log", "natif-lanceur.log", "benchmark-1.log", "play-notes.log", "play-2026-01-02_03-10-05-copie.log", "natif-jeu-20260102-031005.log", "natif-jeu-native-20260102-031005.log" };
            foreach (string o in others) Put(o, "autre", -5000);
            for (int i = 20; i <= 40; i++) { PlayLogs.Rotate(_root, PlayLogs.Classic, PlayLogs.NativeRun, PlayLogs.NativeGame); Put("play.log", "p", i); Put("natif.log", "n", i); Put("natif-jeu-native.log", "j", i); }
            Ok(others.All(o => File.Exists(At(o)) && File.ReadAllText(At(o)) == "autre"), "les autres fichiers ne sont pas touchés");

            // La place.
            Empty();
            long mb = 1 << 20;
            for (int i = 1; i <= 9; i++) Big("play-2026-01-02_03-1" + i + "-00.log", 20 * mb, i);
            Put("natif-2025-01-01_00-00-00.log", "le seul du natif", -9000);
            PlayLogs.Tidy(_root);
            Ok(Directory.GetFiles(_logs).Sum(f => new FileInfo(f).Length) <= PlayLogs.Room && Names("play-*.log").First() == "play-2026-01-02_03-16-00.log", "180 Mo de journaux : ramenés sous 100, les plus vieux d'abord");
            Ok(Names("natif-*.log").Length == 1, "le dernier journal d'un mode reste, même ancien");
            Empty();
            Big("play-2026-01-02_03-11-00.log", 150 * mb, 1);
            PlayLogs.Tidy(_root);
            Ok(Names("play-*.log").Length == 1, "un seul journal, plus gros que la place : gardé");

            // Deux fins à la même seconde, un journal encore ouvert, aucun dossier.
            Empty();
            Put("play-1.log", "a", 1); Put("play-2.log", "b", 1);
            PlayLogs.Tidy(_root);
            Ok(Names("play-*.log").Length == 2 && Read(PlayLogs.Recent(_root, PlayLogs.Classic, 9)).OrderBy(t => t).SequenceEqual(new[] { "a", "b" }), "deux journaux de la même seconde : aucun écrasé");
            Empty();
            Put("play.log", "ouvert", 1);
            using (new FileStream(At("play.log"), FileMode.Open, FileAccess.Write, FileShare.Read)) PlayLogs.Rotate(_root, PlayLogs.Classic);
            Ok(File.ReadAllText(At("play.log")) == "ouvert", "un journal encore ouvert reste en place");
            PlayLogs.Tidy(Path.Combine(_root, "nulle-part"));
            Ok(PlayLogs.Recent(Path.Combine(_root, "nulle-part"), PlayLogs.Classic, 3).Count == 0, "sans dossier logs : rien, sans erreur");

            // Le rapport prend les derniers.
            Empty();
            File.WriteAllText(Path.Combine(_root, @"bin\amertune-native-x86-64-v2.exe"), "x");
            for (int i = 1; i <= 6; i++)
            {
                PlayLogs.Rotate(_root, PlayLogs.Classic, PlayLogs.NativeRun, PlayLogs.NativeGame);
                Put("play.log", "partie " + i, i); Put("natif.log", "dit " + i, i); Put("natif-jeu-native.log", "jeu " + i, i);
            }
            string zip = Report.WriteTo(Path.Combine(_root, "rapport.zip"), _root, new RunEnd(), "");
            Dictionary<string, string> got = new Dictionary<string, string>();
            using (ZipArchive z = ZipFile.OpenRead(zip)) foreach (ZipArchiveEntry e in z.Entries) using (StreamReader r = new StreamReader(e.Open())) got[e.FullName] = r.ReadToEnd();
            Func<string, string[]> of = p => got.Where(k => k.Key.StartsWith(p)).Select(k => k.Value).OrderByDescending(v => v, StringComparer.Ordinal).ToArray();
            Ok(of("play").SequenceEqual(new[] { "partie 6", "partie 5", "partie 4" }), "rapport : les 3 dernières parties classiques");
            Ok(of("natif-jeu").SequenceEqual(new[] { "jeu 6", "jeu 5", "jeu 4" }) && got.ContainsKey("natif.log") && got["natif.log"] == "dit 6", "rapport : les 3 dernières parties natives");
            Console.WriteLine(_good + " bons, " + _bad + " mauvais");
            return _bad;
        }
    }
}
