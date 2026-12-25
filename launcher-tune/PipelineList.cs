// Amertune Launcher : la liste des pipelines connus, fournie avec le lanceur.
//
// Le jeu garde dans created-pipelines.bin chaque pipeline demandé en jouant, et les prépare tous au
// démarrage suivant. Un pipeline absent de cette liste fige l'image une à deux secondes la première
// fois. La liste fournie est ajoutée à celle du joueur : des empreintes de shaders et des états de
// rendu seulement, aucun shader du jeu. Une fiche dont le shader n'est pas encore gardé chez le
// joueur attend : le jeu la passe, et s'en sert au démarrage qui suit.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;

namespace Amertune
{
    internal static class PipelineList
    {
        private const string Resource = "amertune_pipelines.bin.gz";
        private const string FileName = "created-pipelines.bin", MarkName = "amertune-liste.txt";
        private static readonly byte[] Tag = Encoding.ASCII.GetBytes("VICPSOS1");
        private const int MostRecord = 1 << 20;

        /// Ajoute à la liste de `dir` ce qui lui manque. Le nombre de fiches ajoutées ; 0 si elle les a
        /// déjà ; -1 si rien n'a été touché (jeu ouvert, fichier inconnu ou abîmé, disque plein).
        /// Les fiches du joueur restent toutes, à leur place : les nouvelles vont à la suite.
        public static int Merge(string dir, Func<bool> gameRunning)
        {
            byte[] packed;
            using (Stream rs = Assembly.GetExecutingAssembly().GetManifestResourceStream(Resource))
            {
                if (rs == null) return -1;
                packed = ReadAll(rs);
            }
            return Merge(dir, packed, gameRunning);
        }

        private static readonly object One = new object();

        internal static int Merge(string dir, byte[] packed, Func<bool> gameRunning)
        {
            lock (One) return MergeOne(dir, packed, gameRunning);
        }

        private static int MergeOne(string dir, byte[] packed, Func<bool> gameRunning)
        {
            string target = Path.Combine(dir, FileName), mark = Path.Combine(dir, MarkName), beside = target + ".nouveau";
            try
            {
                string stamp = Stamp(packed);
                if (Done(target, mark, stamp)) return 0;
                if (gameRunning()) return -1;

                byte[] old = File.Exists(target) ? File.ReadAllBytes(target) : new byte[0];
                HashSet<Key> known = new HashSet<Key>();
                // Un fichier d'un autre format, ou coupé : c'est au jeu de le reprendre, pas au lanceur.
                if (old.Length > 0 && !Visit(old, (at, len) => known.Add(KeyOf(old, at, len)))) return -1;

                byte[] ours;
                using (GZipStream gz = new GZipStream(new MemoryStream(packed), CompressionMode.Decompress)) ours = ReadAll(gz);
                List<KeyValuePair<int, int>> fresh = new List<KeyValuePair<int, int>>();
                if (!Visit(ours, (at, len) => { if (known.Add(KeyOf(ours, at, len))) fresh.Add(new KeyValuePair<int, int>(at, len)); })) return -1;

                long length = old.Length;
                if (fresh.Count > 0)
                {
                    Directory.CreateDirectory(dir);
                    using (FileStream f = new FileStream(beside, FileMode.Create, FileAccess.Write, FileShare.None, 1 << 20))
                    {
                        if (old.Length > 0) f.Write(old, 0, old.Length);
                        else f.Write(Tag, 0, Tag.Length);
                        // (Chaque fiche avec sa longueur, juste devant elle.)
                        foreach (KeyValuePair<int, int> r in fresh) f.Write(ours, r.Key - 4, r.Value + 4);
                        f.Flush(true);
                        length = f.Length;
                    }
                    // Le jeu a pu s'ouvrir, ou écrire, pendant ce temps : son fichier passe avant le nôtre.
                    if (gameRunning() || (File.Exists(target) ? new FileInfo(target).Length : 0) != old.Length) { Remove(beside); return -1; }
                    if (File.Exists(target)) File.Replace(beside, target, null);
                    else File.Move(beside, target);
                }
                File.WriteAllText(mark, stamp + " " + length.ToString(CultureInfo.InvariantCulture) + Environment.NewLine, new UTF8Encoding(false));
                return fresh.Count;
            }
            catch (Exception)
            {
                Remove(beside);
                return -1;
            }
        }

        /// Cette liste est déjà dans le fichier, qui n'a pas été refait depuis (il ne fait que grandir).
        private static bool Done(string target, string mark, string stamp)
        {
            if (!File.Exists(mark) || !File.Exists(target)) return false;
            string[] said = File.ReadAllText(mark, Encoding.UTF8).Trim().Split(' ');
            long length;
            return said.Length == 2 && said[0] == stamp
                && long.TryParse(said[1], NumberStyles.Integer, CultureInfo.InvariantCulture, out length)
                && new FileInfo(target).Length >= length;
        }

        private static void Remove(string file) { try { File.Delete(file); } catch (Exception) { } }

        private static string Stamp(byte[] packed)
        {
            using (SHA256 sha = SHA256.Create()) return BitConverter.ToString(sha.ComputeHash(packed), 0, 16).Replace("-", "");
        }

        private static byte[] ReadAll(Stream s)
        {
            using (MemoryStream m = new MemoryStream()) { s.CopyTo(m); return m.ToArray(); }
        }

        /// Chaque fiche (où elle commence, sa longueur). Faux si le fichier n'est pas entier et lisible,
        /// par les mêmes règles que le jeu.
        internal static bool Visit(byte[] b, Action<int, int> record)
        {
            if (b.Length < Tag.Length) return false;
            for (int i = 0; i < Tag.Length; i++) if (b[i] != Tag[i]) return false;
            int at = Tag.Length;
            while (at < b.Length)
            {
                if (b.Length - at < 4) return false;
                int len = BitConverter.ToInt32(b, at);
                at += 4;
                if (len <= 0 || len > MostRecord || len > b.Length - at || !Readable(b, at, len)) return false;
                record(at, len);
                at += len;
            }
            return true;
        }

        private static bool Readable(byte[] b, int at, int len)
        {
            int end = at + len, count = b[at++];
            if (end - at < 9 * count + 1) return false;
            for (int i = 0; i < count; i++, at += 9) if (b[at] >= 8) return false;
            return b[at++] == 0 || Parts(b, at, end, null);
        }

        /// Les états d'une fiche : leur type, où ils commencent, leur longueur.
        private static bool Parts(byte[] b, int at, int end, Action<int, int, int> part)
        {
            while (at < end)
            {
                if (end - at < 8) return false;
                int kind = BitConverter.ToInt32(b, at), len = BitConverter.ToInt32(b, at + 4);
                at += 8;
                if (len < 0 || len > end - at) return false;
                if (part != null) part(kind, at, len);
                at += len;
            }
            return true;
        }

        internal struct Key : IEquatable<Key>
        {
            public ulong A, B;
            public bool Equals(Key o) { return A == o.A && B == o.B; }
            public override bool Equals(object o) { return o is Key && Equals((Key)o); }
            public override int GetHashCode() { return A.GetHashCode(); }
        }

        [ThreadStatic] private static SHA256 _sha;

        /// Ce qui distingue une fiche pour le jeu : tout, sauf les octets de remplissage de deux états,
        /// où le jeu laisse ce qui traînait en mémoire.
        internal static Key KeyOf(byte[] b, int at, int len)
        {
            byte[] r = new byte[len];
            Buffer.BlockCopy(b, at, r, 0, len);
            int state = 1 + 9 * r[0];
            if (r[state] != 0)
                Parts(r, state + 1, len, (kind, from, size) =>
                {
                    if (kind == 8)          // mélange : 8 cibles de 40 octets, dont 37 utiles
                        for (int t = 0; t < 8; t++) Clear(r, from, size, 8 + 40 * t + 37, 3);
                    else if (kind == 11 || kind == 21)   // profondeur et pochoir : deux masques d'un octet
                        Clear(r, from, size, 18, 2);
                });
            if (_sha == null) _sha = SHA256.Create();
            byte[] h = _sha.ComputeHash(r);
            return new Key { A = BitConverter.ToUInt64(h, 0), B = BitConverter.ToUInt64(h, 8) };
        }

        private static void Clear(byte[] r, int from, int size, int at, int n)
        {
            for (int i = at; i < at + n && i < size; i++) r[from + i] = 0;
        }
    }
}
