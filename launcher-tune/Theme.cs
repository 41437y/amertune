// SPDX-License-Identifier: GPL-3.0-or-later
// Theme.cs - l'apparence du lanceur d'amertune : le coucher de soleil de son logo.
//
// Tout est dessiné ici, sans dépendance : le décor des fenêtres, les cartes, les boutons,
// les listes, les cases, le curseur et la barre de progression. Les tailles sont celles
// d'un écran à 96 points par pouce et passent par Theme.S().

using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Text;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace Amertune
{
    static class Theme
    {
        public static readonly Color Ink = Rgb(0xF2E8FF), Dim = Rgb(0xB9A3CC), Pink = Rgb(0xFF3FA4), Rose = Rgb(0xFF8BD0),
            Good = Rgb(0x7DFFB2), Warn = Rgb(0xFFC46B), Bad = Rgb(0xFF8A96), Night = Rgb(0x1B0A33), Field = Rgb(0x0C0618), FieldEdge = Rgb(0x7B4EA6);

        /// L'échelle de l'écran, réduite s'il le faut pour que la fenêtre principale y tienne.
        public static float K = Scale();

        private static float Scale()
        {
            float dpi;
            using (Graphics g = Graphics.FromHwnd(IntPtr.Zero)) dpi = g.DpiX / 96f;
            Rectangle room = Screen.PrimaryScreen.WorkingArea;
            return Math.Max(0.7f, Math.Min(dpi, Math.Min(room.Width / 1016f, room.Height / 800f)));
        }

        public static int S(double v) { return (int)Math.Round(v * K); }
        public static Padding Pad(double left, double top, double right, double bottom) { return new Padding(S(left), S(top), S(right), S(bottom)); }
        public static Color Rgb(int v) { return Color.FromArgb(255, (v >> 16) & 255, (v >> 8) & 255, v & 255); }
        public static Color A(Color c, double alpha) { return Color.FromArgb((int)(255 * alpha), c); }

        public static Font Body(double px) { return new Font("Segoe UI", (float)(px * K), FontStyle.Regular, GraphicsUnit.Pixel); }
        public static Font Bold(double px) { return new Font("Segoe UI", (float)(px * K), FontStyle.Bold, GraphicsUnit.Pixel); }

        /// La graisse la plus forte de Segoe UI, ou son gras si Windows n'a pas cette police.
        public static Font Black(double px)
        {
            try { using (FontFamily f = new FontFamily("Segoe UI Black")) return new Font(f, (float)(px * K), FontStyle.Regular, GraphicsUnit.Pixel); }
            catch (ArgumentException) { return Bold(px); }
        }

        public static GraphicsPath Round(RectangleF r, float radius)
        {
            float d = Math.Max(1f, Math.Min(radius * 2, Math.Min(r.Width, r.Height)));
            GraphicsPath p = new GraphicsPath();
            p.AddArc(r.X, r.Y, d, d, 180, 90);
            p.AddArc(r.Right - d, r.Y, d, d, 270, 90);
            p.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
            p.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
            p.CloseFigure();
            return p;
        }

        public static void Box(Graphics g, RectangleF r, double radius, Brush fill, Color edge, double width)
        {
            float w = (float)(width * K);
            r.Inflate(-w / 2, -w / 2);
            using (GraphicsPath p = Round(r, (float)(radius * K)))
            {
                if (fill != null) g.FillPath(fill, p);
                if (width > 0) using (Pen pen = new Pen(edge, w)) g.DrawPath(pen, p);
            }
        }

        public static void Smooth(Graphics g)
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
        }

        private static readonly StringFormat Tight = new StringFormat(StringFormat.GenericTypographic) { FormatFlags = StringFormatFlags.MeasureTrailingSpaces | StringFormatFlags.NoWrap };

        private static StringFormat Lines(bool wrap, bool middle)
        {
            StringFormat f = new StringFormat(StringFormat.GenericTypographic) { FormatFlags = wrap ? 0 : StringFormatFlags.NoWrap };
            if (middle) f.LineAlignment = StringAlignment.Center;
            if (!wrap) f.Trimming = StringTrimming.EllipsisCharacter;
            return f;
        }

        // En français, « : » et « % » ne passent pas seuls à la ligne.
        private static string Bound(string text) { return text.Replace(" :", "\u00a0:").Replace(" %", "\u00a0%"); }

        public static Size MeasureSay(string text, Font f, int width)
        {
            using (Graphics g = Graphics.FromHwnd(IntPtr.Zero))
            using (StringFormat lines = Lines(true, false))
            {
                g.TextRenderingHint = TextRenderingHint.ClearTypeGridFit;
                SizeF s = g.MeasureString(Bound(text), f, new SizeF(width > 0 ? width : 4096, 8192), lines);
                return new Size((int)Math.Ceiling(s.Width) + 1, (int)Math.Ceiling(s.Height));
            }
        }

        /// Écrit un texte courant ; `wrap` : sur plusieurs lignes, sinon coupé par « … ».
        public static void Say(Graphics g, string text, Font f, Color c, RectangleF r, bool wrap, bool middle)
        {
            using (StringFormat lines = Lines(wrap, middle))
            using (SolidBrush b = new SolidBrush(c))
            {
                TextRenderingHint before = g.TextRenderingHint;
                g.TextRenderingHint = TextRenderingHint.ClearTypeGridFit;
                g.DrawString(Bound(text), f, b, r, lines);
                g.TextRenderingHint = before;
            }
        }

        /// La taille d'un texte dont les lettres sont espacées.
        public static SizeF Measure(Graphics g, string text, Font f, double spacing)
        {
            float w = 0;
            foreach (char c in text) w += g.MeasureString(c.ToString(), f, 4096, Tight).Width + (float)(spacing * K);
            return new SizeF(Math.Max(0, w - (float)(spacing * K)), f.GetHeight(g));
        }

        public static Size Measure(string text, Font f, double spacing)
        {
            using (Graphics g = Graphics.FromHwnd(IntPtr.Zero)) { Smooth(g); return Size.Ceiling(Measure(g, text, f, spacing)); }
        }

        public static void Spaced(Graphics g, string text, Font f, Color c, float x, float y, double spacing)
        {
            using (SolidBrush b = new SolidBrush(c))
                foreach (char ch in text)
                {
                    g.DrawString(ch.ToString(), f, b, x, y, Tight);
                    x += g.MeasureString(ch.ToString(), f, 4096, Tight).Width + (float)(spacing * K);
                }
        }

        /// Un texte blanc entouré d'une lueur rose.
        public static void Glow(Graphics g, string text, Font f, float x, float y, double spacing)
        {
            using (GraphicsPath p = new GraphicsPath())
            {
                float at = x;
                foreach (char ch in text)
                {
                    p.AddString(ch.ToString(), f.FontFamily, (int)f.Style, f.Size, new PointF(at, y), Tight);
                    at += g.MeasureString(ch.ToString(), f, 4096, Tight).Width + (float)(spacing * K);
                }
                foreach (int w in new[] { 14, 10, 7, 4 })
                    using (Pen pen = new Pen(A(Pink, 0.13), w * K) { LineJoin = LineJoin.Round }) g.DrawPath(pen, p);
                using (SolidBrush b = new SolidBrush(Color.White)) g.FillPath(b, p);
            }
        }

        /// Le halo d'une forme arrondie, autour de `r`.
        public static void Halo(Graphics g, RectangleF r, double radius, Color c, double alpha, double reach)
        {
            for (int i = 4; i >= 1; i--)
            {
                float by = (float)(reach * K * i / 4);
                using (GraphicsPath p = Round(RectangleF.Inflate(r, by, by), (float)(radius * K) + by))
                using (SolidBrush b = new SolidBrush(A(c, alpha / 4))) g.FillPath(b, p);
            }
        }

        public static LinearGradientBrush Sunset(RectangleF r)
        {
            r.Inflate(1, 1);
            return new LinearGradientBrush(r, Color.Black, Color.Black, LinearGradientMode.Horizontal)
            {
                InterpolationColors = new ColorBlend
                {
                    Colors = new[] { Rgb(0xFF3F7A), Rgb(0xFF7A2F), Rgb(0xFFB43A) },
                    Positions = new[] { 0f, 0.6f, 1f }
                }
            };
        }

        // ---------------- Décor ----------------

        /// Le ciel, le soleil rayé en haut à droite et la grille au sol.
        public static Bitmap Backdrop(Size size, bool scene)
        {
            int w = Math.Max(1, size.Width), h = Math.Max(1, size.Height);
            Bitmap b = new Bitmap(w, h, System.Drawing.Imaging.PixelFormat.Format32bppPArgb);
            using (Graphics g = Graphics.FromImage(b))
            {
                Smooth(g);
                using (LinearGradientBrush sky = new LinearGradientBrush(new Rectangle(0, -1, w, h + 2), Color.Black, Color.Black, LinearGradientMode.Vertical))
                {
                    sky.InterpolationColors = new ColorBlend { Colors = new[] { Rgb(0x1B0A33), Rgb(0x3A0F55), Rgb(0x7A1665) }, Positions = new[] { 0f, 0.55f, 1f } };
                    g.FillRectangle(sky, 0, 0, w, h);
                }
                double alpha = scene ? 1 : 0.45;
                Sun(g, new RectangleF(w - S(205), S(-24), S(260), S(260)), 0.18 * alpha);
                Ground(g, w, h, S(scene ? 190 : 110), 0.20 * alpha);
            }
            return b;
        }

        private static void Sun(Graphics g, RectangleF r, double alpha)
        {
            using (LinearGradientBrush fill = new LinearGradientBrush(RectangleF.Inflate(r, 1, 1), Color.Black, Color.Black, LinearGradientMode.Vertical))
            using (GraphicsPath disc = new GraphicsPath())
            using (Region clip = new Region())
            {
                fill.InterpolationColors = new ColorBlend { Colors = new[] { A(Rgb(0xFFD24A), alpha), A(Rgb(0xFF7A2F), alpha), A(Rgb(0xFF3F7A), alpha) }, Positions = new[] { 0f, 0.5f, 1f } };
                disc.AddEllipse(r);
                clip.MakeEmpty();
                for (float y = r.Y; y < r.Bottom; y += 24 * K) clip.Union(new RectangleF(r.X, y, r.Width, 18 * K));
                g.Clip = clip;
                g.FillPath(fill, disc);
                g.ResetClip();
            }
        }

        private static void Ground(Graphics g, int w, int h, int tall, double alpha)
        {
            int top = h - tall;
            g.SetClip(new Rectangle(0, top, w, tall));
            using (LinearGradientBrush fade = new LinearGradientBrush(new Rectangle(0, top - 1, w, tall + 2), A(Pink, 0), A(Pink, alpha * 1.4), LinearGradientMode.Vertical))
            using (Pen pen = new Pen(fade, Math.Max(1f, 1.2f * K)))
            {
                for (int i = 0; i <= 9; i++)
                {
                    float y = top + tall * (float)Math.Pow(i / 9.0, 2);
                    g.DrawLine(pen, 0, y, w, y);
                }
                // Les lignes fuyantes partent d'un point au-dessus de l'horizon.
                float vx = w / 2f, vy = top - tall * 0.35f;
                for (int i = -16; i <= 16; i++) g.DrawLine(pen, vx, vy, vx + i * w / 9f, h);
            }
            g.ResetClip();
        }

        private static Image _logo;
        private static bool _logoRead;

        /// Le logo en 256 points, pris dans l'icône rangée dans l'exe ; null s'il n'y est pas.
        public static Image Logo()
        {
            if (_logoRead) return _logo;
            _logoRead = true;
            try
            {
                using (Stream s = Assembly.GetExecutingAssembly().GetManifestResourceStream("amertune.ico"))
                {
                    if (s == null) return null;
                    byte[] d = new BinaryReader(s).ReadBytes((int)s.Length);
                    for (int i = 0; i < BitConverter.ToUInt16(d, 4); i++)
                        if (d[6 + 16 * i] == 0)
                            _logo = Image.FromStream(new MemoryStream(d, BitConverter.ToInt32(d, 6 + 16 * i + 12), BitConverter.ToInt32(d, 6 + 16 * i + 8)));
                }
            }
            catch (Exception) { _logo = null; }
            return _logo;
        }

        // ---------------- Fenêtres de Windows ----------------

        [DllImport("dwmapi.dll")]
        private static extern int DwmSetWindowAttribute(IntPtr hwnd, int what, ref int value, int size);
        [DllImport("uxtheme.dll", CharSet = CharSet.Unicode)]
        private static extern int SetWindowTheme(IntPtr hwnd, string app, string ids);

        /// Barre de titre sombre, à la couleur du décor sous Windows 11 ; sans effet sur un Windows plus ancien.
        public static void DarkTitle(IntPtr hwnd)
        {
            try
            {
                int on = 1, caption = ColorTranslator.ToWin32(Night), text = ColorTranslator.ToWin32(Ink);
                if (DwmSetWindowAttribute(hwnd, 20, ref on, 4) != 0) DwmSetWindowAttribute(hwnd, 19, ref on, 4);
                DwmSetWindowAttribute(hwnd, 35, ref caption, 4);
                DwmSetWindowAttribute(hwnd, 36, ref text, 4);
            }
            catch (DllNotFoundException) { }
            catch (EntryPointNotFoundException) { }
        }

        public static void DarkScroll(IntPtr hwnd)
        {
            try { SetWindowTheme(hwnd, "DarkMode_Explorer", null); }
            catch (DllNotFoundException) { }
        }

        // ---------------- Morceaux de fenêtre ----------------

        public static Label Text(string text, Color color, double px)
        {
            return new Say { Text = text, ForeColor = color, Font = Body(px), AutoSize = true, BackColor = Color.Transparent, Margin = Pad(0, 2, 0, 2), UseMnemonic = false };
        }

        public static Label Text(string text) { return Text(text, Ink, 13.5); }
        public static Label Small(string text) { return Text(text, Dim, 12.5); }

        public static Label Small(string text, int width)
        {
            Label l = Small(text);
            l.MaximumSize = new Size(S(width), 0);
            return l;
        }
    }

    /// Un texte, écrit comme tous les autres du thème.
    sealed class Say : Label
    {
        public override Size GetPreferredSize(Size proposed) { return Text.Length == 0 ? Size.Empty : Theme.MeasureSay(Text, Font, MaximumSize.Width); }

        protected override void OnPaint(PaintEventArgs e)
        {
            Theme.Smooth(e.Graphics);
            Theme.Say(e.Graphics, Text, Font, ForeColor, new RectangleF(0, 0, Width + 1, Height + 2), true, false);
        }
    }

    /// Une fenêtre avec le décor ; `Scene` : décor entier (la principale), sinon plus discret.
    class NeonForm : Form
    {
        protected bool Scene;
        private Bitmap _back;

        public NeonForm()
        {
            AutoScaleMode = AutoScaleMode.None;
            BackColor = Theme.Rgb(0x3A0F55);
            ForeColor = Theme.Ink;
            Font = Theme.Body(13.5);
            MaximizeBox = false;
            SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
        }

        protected void AsDialog(string title)
        {
            Text = title;
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MinimizeBox = false;
            StartPosition = FormStartPosition.CenterParent;
            AutoSize = true;
            AutoSizeMode = AutoSizeMode.GrowAndShrink;
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            Theme.DarkTitle(Handle);
        }

        protected override void OnPaintBackground(PaintEventArgs e)
        {
            if (ClientSize.Width < 1 || ClientSize.Height < 1) return;
            if (_back == null || _back.Size != ClientSize)
            {
                if (_back != null) _back.Dispose();
                _back = Theme.Backdrop(ClientSize, Scene);
            }
            e.Graphics.DrawImageUnscaled(_back, 0, 0);
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing && _back != null) { _back.Dispose(); _back = null; }
            base.Dispose(disposing);
        }
    }

    /// Une grille transparente, sans scintillement.
    class Grid : TableLayoutPanel
    {
        public Grid(int columns)
        {
            SetStyle(ControlStyles.SupportsTransparentBackColor | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            BackColor = Color.Transparent;
            ColumnCount = columns;
            AutoSize = true;
            AutoSizeMode = AutoSizeMode.GrowAndShrink;
            Margin = Padding.Empty;
        }

        public void Wide(int column)
        {
            ColumnStyles.Clear();
            for (int i = 0; i < ColumnCount; i++) ColumnStyles.Add(i == column ? new ColumnStyle(SizeType.Percent, 100) : new ColumnStyle(SizeType.AutoSize));
        }

        public void Add(Control c, int column, int row, int span)
        {
            Controls.Add(c, column, row);
            if (span > 1) SetColumnSpan(c, span);
        }
    }

    class Row : FlowLayoutPanel
    {
        public Row()
        {
            SetStyle(ControlStyles.SupportsTransparentBackColor | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer, true);
            BackColor = Color.Transparent;
            AutoSize = true;
            AutoSizeMode = AutoSizeMode.GrowAndShrink;
            WrapContents = false;
            Margin = Padding.Empty;
        }
    }

    /// Une carte sombre à bord rose, son nom en haut (rangée 0) quand elle en a un.
    sealed class Card : Grid
    {
        public Card(string heading, int columns) : base(columns)
        {
            Padding = Theme.Pad(14, 12, 14, 12);
            Margin = Theme.Pad(0, 0, 0, 14);
            Anchor = AnchorStyles.Left | AnchorStyles.Right | AnchorStyles.Top;
            if (heading != null) Add(new Heading(heading), 0, 0, columns);
        }

        protected override void OnPaintBackground(PaintEventArgs e)
        {
            base.OnPaintBackground(e);
            Theme.Smooth(e.Graphics);
            using (SolidBrush b = new SolidBrush(Theme.A(Theme.Rgb(0x140826), 0.80)))
                Theme.Box(e.Graphics, ClientRectangle, 10, b, Theme.A(Theme.Pink, 0.40), 1);
        }
    }

    /// Un tableau de résultats : un trait entre les rangées, et une rangée mise en avant.
    sealed class ResultTable : Grid
    {
        public int Chosen = -1;
        public ResultTable(int columns) : base(columns) { Anchor = AnchorStyles.Left | AnchorStyles.Right; }

        public void Line(bool head, params string[] cells)
        {
            int row = RowCount;
            RowCount = row + 1;
            for (int c = 0; c < cells.Length; c++)
            {
                Label l = head ? Theme.Small(cells[c]) : Theme.Text(cells[c]);
                l.Margin = Theme.Pad(8, 6, 14, 6);
                Controls.Add(l, c, row);
            }
        }

        /// Une rangée à choisir : son bouton, puis ses cellules. Un clic n'importe où dessus la choisit.
        public void Choice(NeonRadio pick, bool on, params string[] cells)
        {
            int row = RowCount;
            RowCount = row + 1;
            pick.Margin = Theme.Pad(8, 5, 14, 5);
            pick.CheckedChanged += (s, e) => { if (pick.Checked) { Chosen = row; Invalidate(); } };
            Controls.Add(pick, 0, row);
            for (int c = 0; c < cells.Length; c++)
            {
                Label l = Theme.Text(cells[c]);
                l.Margin = Theme.Pad(8, 6, 14, 6);
                l.Click += (s, e) => { pick.Checked = true; pick.Focus(); };
                Controls.Add(l, c + 1, row);
            }
            if (on) pick.Checked = true;
        }

        protected override void OnPaintBackground(PaintEventArgs e)
        {
            base.OnPaintBackground(e);
            int[] rows = GetRowHeights();
            int y = 0;
            using (SolidBrush chosen = new SolidBrush(Theme.A(Theme.Pink, 0.15)))
            using (Pen line = new Pen(Theme.A(Theme.Pink, 0.25)))
                for (int i = 0; i < rows.Length; i++)
                {
                    if (i == Chosen) e.Graphics.FillRectangle(chosen, 0, y, Width, rows[i]);
                    y += rows[i];
                    if (rows[i] > 0 && y < Height - 2) e.Graphics.DrawLine(line, 0, y, Width, y);
                }
        }
    }

    /// Ce que les contrôles dessinés ont en commun : le fond de leur parent.
    abstract class Drawn : Control
    {
        protected Drawn()
        {
            SetStyle(ControlStyles.SupportsTransparentBackColor | ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            BackColor = Color.Transparent;
        }

        protected override void OnEnabledChanged(EventArgs e) { base.OnEnabledChanged(e); Invalidate(); }
        protected override void OnTextChanged(EventArgs e) { base.OnTextChanged(e); Invalidate(); }
    }

    /// Le nom d'une carte : petites capitales roses espacées.
    sealed class Heading : Drawn
    {
        public Heading(string text)
        {
            Text = text.ToUpper(System.Globalization.CultureInfo.CurrentCulture);
            Font = Theme.Bold(12);
            TabStop = false;
            Margin = Theme.Pad(0, 0, 0, 6);
            Size = Theme.Measure(Text, Font, 2) + new Size(Theme.S(4), Theme.S(2));
            AccessibleRole = AccessibleRole.StaticText;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Theme.Smooth(e.Graphics);
            Theme.Spaced(e.Graphics, Text, Font, Theme.Rose, 0, 0, 2);
        }
    }

    /// Un texte blanc à lueur rose : un titre, un grand chiffre.
    sealed class GlowText : Drawn
    {
        public GlowText(string text, double px)
        {
            Text = text;
            Font = Theme.Black(px);
            TabStop = false;
            Margin = Padding.Empty;
            Size = Theme.Measure(text, Font, 0) + new Size(Theme.S(20), Theme.S(12));
            AccessibleRole = AccessibleRole.StaticText;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Theme.Smooth(e.Graphics);
            Theme.Glow(e.Graphics, Text, Font, Theme.S(8), Theme.S(5), 0);
        }
    }

    /// L'en-tête : le logo, le nom, ses auteurs et les étoiles du logo.
    sealed class Banner : Drawn
    {
        private readonly string _by;
        private readonly Font _small = Theme.Body(14);

        public Banner(string by)
        {
            _by = by;
            Text = "AMERTUNE";
            Font = Theme.Black(40);
            TabStop = false;
            Margin = Padding.Empty;
            Size = new Size(Theme.S(470), Theme.S(112));
            AccessibleRole = AccessibleRole.StaticText;
            AccessibleName = "Amertune, " + by;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            Theme.Smooth(g);
            RectangleF logo = new RectangleF(Theme.S(12), Theme.S(12), Theme.S(86), Theme.S(86));
            Image im = Theme.Logo();
            if (im != null)
            {
                Theme.Halo(g, logo, 16, Theme.Pink, 0.40, 11);
                g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                g.DrawImage(im, logo);
            }
            float x = im == null ? Theme.S(12) : logo.Right + Theme.S(18);
            Theme.Glow(g, Text, Font, x, Theme.S(4), 4);
            Theme.Spaced(g, _by, _small, Theme.Rgb(0xD9B8F0), x + Theme.S(2), Theme.S(60), 0);
            for (int i = 0; i < 6; i++) Star(g, x + Theme.S(9 + i * 19), Theme.S(91), Theme.S(8), i < 3 ? Color.White : Theme.Rgb(0x6A3C8A));
        }

        private static void Star(Graphics g, float x, float y, float r, Color c)
        {
            PointF[] p = new PointF[10];
            for (int i = 0; i < 10; i++)
            {
                double a = Math.PI * (i / 5.0 - 0.5), d = i % 2 == 0 ? r : r * 0.42;
                p[i] = new PointF(x + (float)(Math.Cos(a) * d), y + (float)(Math.Sin(a) * d));
            }
            using (SolidBrush b = new SolidBrush(c)) g.FillPolygon(b, p);
        }
    }

    enum Look { Outline, Small, Sun, BigSun }

    /// Un bouton à bord rose, ou couleur coucher de soleil pour l'action principale.
    sealed class NeonButton : Button
    {
        private readonly Look _look;
        /// Ce qui est écrit à droite, le nom passant à gauche.
        public string Side;
        private bool _over, _down;

        public NeonButton(string text, Look look)
        {
            _look = look;
            SetStyle(ControlStyles.Opaque, false);
            SetStyle(ControlStyles.SupportsTransparentBackColor | ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            BackColor = Color.Transparent;
            Font = look == Look.BigSun ? Theme.Black(19) : Theme.Bold(look == Look.Small ? 12.5 : 13);
            Margin = Theme.Pad(4, 3, 4, 3);
            UseMnemonic = false;
            Text = text;
            AutoSize = true;
            AutoSizeMode = AutoSizeMode.GrowAndShrink;
        }

        private double Spacing { get { return _look == Look.BigSun ? 2 : _look == Look.Small ? 0.3 : 1; } }
        private bool IsSun { get { return _look == Look.Sun || _look == Look.BigSun; } }

        public override Size GetPreferredSize(Size proposed)
        {
            Size t = Theme.Measure(Text, Font, Spacing);
            int w = _look == Look.Small ? 10 : 16, h = _look == Look.Small ? 5 : _look == Look.BigSun ? 16 : 9;
            Size s = new Size(t.Width + Theme.S(2 * w + 4), t.Height + Theme.S(2 * h));
            return new Size(Math.Max(s.Width, MinimumSize.Width), Math.Max(s.Height, MinimumSize.Height));
        }

        protected override void OnMouseEnter(EventArgs e) { _over = true; base.OnMouseEnter(e); Invalidate(); }
        protected override void OnMouseLeave(EventArgs e) { _over = _down = false; base.OnMouseLeave(e); Invalidate(); }
        protected override void OnMouseDown(MouseEventArgs e) { _down = e.Button == MouseButtons.Left; base.OnMouseDown(e); Invalidate(); }
        protected override void OnMouseUp(MouseEventArgs e) { _down = false; base.OnMouseUp(e); Invalidate(); }
        protected override void OnEnabledChanged(EventArgs e) { base.OnEnabledChanged(e); Invalidate(); }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            Theme.Smooth(g);
            double radius = _look == Look.BigSun ? 10 : _look == Look.Small ? 6 : 8;
            RectangleF r = ClientRectangle;
            Color ink;
            if (IsSun && Enabled)
            {
                RectangleF body = RectangleF.Inflate(r, -Theme.S(3), -Theme.S(3));
                Theme.Halo(g, body, radius, Theme.Rgb(0xFF7A2F), _over ? 0.55 : 0.35, 3);
                using (Brush b = Theme.Sunset(body)) Theme.Box(g, body, radius, b, Color.Transparent, 0);
                if (_over || _down) using (SolidBrush b = new SolidBrush(_down ? Color.FromArgb(40, 0, 0, 0) : Color.FromArgb(28, 255, 255, 255))) Theme.Box(g, body, radius, b, Color.Transparent, 0);
                ink = Color.White;
            }
            else
            {
                Color fill = _down ? Theme.A(Theme.Pink, 0.45) : _over ? Theme.A(Theme.Pink, 0.25) : Theme.A(Theme.Night, 0.67);
                using (SolidBrush b = new SolidBrush(Enabled ? fill : Theme.A(Theme.Night, 0.45))) Theme.Box(g, r, radius, b, Theme.A(Theme.Pink, Enabled ? 1 : 0.30), _look == Look.Small ? 1.5 : 2);
                ink = Enabled ? Theme.Rgb(0xFFD6EE) : Theme.A(Theme.Dim, 0.60);
            }
            if (Focused && ShowFocusCues) Theme.Box(g, RectangleF.Inflate(r, -Theme.S(5), -Theme.S(5)), radius - 2, null, Color.White, 1);

            SizeF t = Theme.Measure(g, Text, Font, Spacing);
            float y = (r.Height - t.Height) / 2, x = Side == null ? (r.Width - t.Width) / 2 : Theme.S(18);
            if (IsSun && Enabled) Theme.Spaced(g, Text, Font, Color.FromArgb(110, 60, 0, 40), x, y + Theme.S(1.5), Spacing);
            Theme.Spaced(g, Text, Font, ink, x, y, Spacing);
            if (Side != null)
            {
                SizeF s = Theme.Measure(g, Side, Font, 0);
                Theme.Spaced(g, Side, Font, ink, r.Width - s.Width - Theme.S(18), y, 0);
            }
        }
    }

    /// Le dessin commun d'une case et d'un choix : la marque à gauche, le texte après.
    static class Mark
    {
        private const int Side = 16, Gap = 8;

        public static Size Preferred(Control c)
        {
            int most = c.MaximumSize.Width > 0 ? c.MaximumSize.Width - Theme.S(Side + Gap) : 4096;
Size t = Theme.MeasureSay(c.Text, c.Font, most);
            return new Size(t.Width + Theme.S(Side + Gap + 4), Math.Max(t.Height, Theme.S(Side)) + Theme.S(6));
        }

        public static void Paint(Graphics g, Control c, bool on, bool round, bool cue)
        {
            Theme.Smooth(g);
            int side = Theme.S(Side);
            RectangleF m = new RectangleF(Theme.S(2), (c.Height - side) / 2f, side, side);
            double radius = round ? Side / 2.0 : 4, faded = c.Enabled ? 1 : 0.35;
            if (on && c.Enabled) Theme.Halo(g, m, radius, Theme.Pink, 0.35, 2);
            using (SolidBrush fill = new SolidBrush(on && !round ? Theme.A(Theme.Pink, faded) : Theme.Field)) Theme.Box(g, m, radius, fill, Theme.A(Theme.Pink, faded), 2);
            if (on && round) using (SolidBrush dot = new SolidBrush(Theme.A(Theme.Pink, faded))) g.FillEllipse(dot, RectangleF.Inflate(m, -Theme.S(4.5), -Theme.S(4.5)));
            if (on && !round) using (Pen tick = new Pen(Color.White, 2 * Theme.K) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round })
                g.DrawLines(tick, new[] { new PointF(m.X + side * 0.25f, m.Y + side * 0.53f), new PointF(m.X + side * 0.43f, m.Y + side * 0.71f), new PointF(m.X + side * 0.76f, m.Y + side * 0.31f) });
            Rectangle text = new Rectangle(Theme.S(Side + Gap), 0, c.Width - Theme.S(Side + Gap), c.Height);
            Theme.Say(g, c.Text, c.Font, c.Enabled ? Theme.Ink : Theme.A(Theme.Dim, 0.6), new RectangleF(text.X, text.Y, text.Width + 1, text.Height), true, true);
            if (cue) ControlPaint.DrawFocusRectangle(g, Rectangle.Inflate(text, 0, -1), Theme.Rose, Theme.Night);
        }
    }

    sealed class NeonCheck : CheckBox
    {
        public NeonCheck(string text)
        {
            SetStyle(ControlStyles.Opaque, false);
            SetStyle(ControlStyles.SupportsTransparentBackColor | ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer, true);
            BackColor = Color.Transparent;
            Font = Theme.Body(13.5);
            Margin = Theme.Pad(0, 2, 0, 2);
            Text = text;
            AutoSize = true;
        }

        public override Size GetPreferredSize(Size proposed) { return Mark.Preferred(this); }
        protected override void OnPaint(PaintEventArgs e) { Mark.Paint(e.Graphics, this, Checked, false, Focused && ShowFocusCues); }
    }

    sealed class NeonRadio : RadioButton
    {
        public NeonRadio(string text)
        {
            SetStyle(ControlStyles.Opaque, false);
            SetStyle(ControlStyles.SupportsTransparentBackColor | ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer, true);
            BackColor = Color.Transparent;
            Font = Theme.Body(13.5);
            Margin = Theme.Pad(0, 2, 14, 2);
            Text = text;
            AutoSize = true;
        }

        public override Size GetPreferredSize(Size proposed) { return Mark.Preferred(this); }
        protected override void OnPaint(PaintEventArgs e) { Mark.Paint(e.Graphics, this, Checked, true, Focused && ShowFocusCues); }
    }

    /// Une liste déroulante sombre à flèche rose.
    sealed class NeonCombo : ComboBox
    {
        private bool _over;

        public NeonCombo(int width)
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            DropDownStyle = ComboBoxStyle.DropDownList;
            DrawMode = DrawMode.OwnerDrawFixed;
            FlatStyle = FlatStyle.Flat;
            Font = Theme.Body(13.5);
            ItemHeight = Theme.S(21);
            BackColor = Theme.Field;
            ForeColor = Color.White;
            Width = Theme.S(width);
            Margin = Theme.Pad(0, 3, 0, 3);
        }

        /// La liste ouverte montre ses lignes en entier, même plus larges que le champ.
        protected override void OnDropDown(EventArgs e)
        {
            int widest = Width;
            foreach (object o in Items) widest = Math.Max(widest, TextRenderer.MeasureText(GetItemText(o), Font).Width + Theme.S(16));
            DropDownWidth = widest;
            base.OnDropDown(e);
        }

        protected override void OnDropDownClosed(EventArgs e) { base.OnDropDownClosed(e); Invalidate(); }
        protected override void OnSelectedIndexChanged(EventArgs e) { base.OnSelectedIndexChanged(e); Invalidate(); }
        protected override void OnMouseEnter(EventArgs e) { _over = true; base.OnMouseEnter(e); Invalidate(); }
        protected override void OnMouseLeave(EventArgs e) { _over = false; base.OnMouseLeave(e); Invalidate(); }
        protected override void OnGotFocus(EventArgs e) { base.OnGotFocus(e); Invalidate(); }
        protected override void OnLostFocus(EventArgs e) { base.OnLostFocus(e); Invalidate(); }
        protected override void OnEnabledChanged(EventArgs e) { base.OnEnabledChanged(e); Invalidate(); }

        protected override void OnDrawItem(DrawItemEventArgs e)
        {
            if (e.Index < 0) return;
            bool on = (e.State & DrawItemState.Selected) != 0;
            using (SolidBrush b = new SolidBrush(on ? Theme.Rgb(0x8A1F66) : Theme.Field)) e.Graphics.FillRectangle(b, e.Bounds);
            Rectangle r = new Rectangle(e.Bounds.X + Theme.S(8), e.Bounds.Y, e.Bounds.Width - Theme.S(8), e.Bounds.Height);
            Theme.Smooth(e.Graphics);
            Theme.Say(e.Graphics, GetItemText(Items[e.Index]), Font, Color.White, r, false, true);
        }

        // Une liste ne sait pas être transparente : ses coins reprennent le fond du parent.
        protected override void OnPaintBackground(PaintEventArgs e)
        {
            if (Parent == null) return;
            GraphicsState s = e.Graphics.Save();
            e.Graphics.TranslateTransform(-Left, -Top);
            using (PaintEventArgs p = new PaintEventArgs(e.Graphics, Bounds)) InvokePaintBackground(Parent, p);
            e.Graphics.Restore(s);
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            Theme.Smooth(g);
            double faded = Enabled ? 1 : 0.4;
            using (SolidBrush b = new SolidBrush(Theme.A(Theme.Field, Enabled ? 1 : 0.6)))
                Theme.Box(g, ClientRectangle, 6, b, Focused || _over ? Theme.A(Theme.Pink, faded) : Theme.A(Theme.FieldEdge, faded), 1);
            float x = Width - Theme.S(16), y = Height / 2f;
            using (Pen p = new Pen(Theme.A(Theme.Rose, faded), 2 * Theme.K) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round })
                g.DrawLines(p, new[] { new PointF(x - Theme.S(4), y - Theme.S(2)), new PointF(x, y + Theme.S(2)), new PointF(x + Theme.S(4), y - Theme.S(2)) });
            Rectangle r = new Rectangle(Theme.S(10), 0, Width - Theme.S(36), Height);
            Theme.Say(g, SelectedIndex < 0 ? "" : GetItemText(SelectedItem), Font, Enabled ? Color.White : Theme.A(Theme.Dim, 0.6), r, false, true);
        }
    }

    /// Un curseur : souris, molette et flèches du clavier.
    sealed class NeonSlider : Drawn
    {
        public int Minimum = 0, Maximum = 10;
        private int _value;
        public event EventHandler ValueChanged;

        public NeonSlider(int width)
        {
            SetStyle(ControlStyles.Selectable, true);
            TabStop = true;
            Size = new Size(Theme.S(width), Theme.S(26));
            Margin = Theme.Pad(0, 2, 0, 2);
            AccessibleRole = AccessibleRole.Slider;
        }

        public int Value
        {
            get { return _value; }
            set
            {
                int v = Math.Max(Minimum, Math.Min(Maximum, value));
                if (v == _value) return;
                _value = v;
                Invalidate();
                if (ValueChanged != null) ValueChanged(this, EventArgs.Empty);
            }
        }

        private float End { get { return Theme.S(11); } }

        private void At(int x) { Value = Minimum + (int)Math.Round((x - End) / (Width - 2 * End) * (Maximum - Minimum)); }

        protected override void OnMouseDown(MouseEventArgs e) { base.OnMouseDown(e); Focus(); if (e.Button == MouseButtons.Left) At(e.X); }
        protected override void OnMouseMove(MouseEventArgs e) { base.OnMouseMove(e); if (e.Button == MouseButtons.Left) At(e.X); }
        protected override void OnMouseWheel(MouseEventArgs e) { base.OnMouseWheel(e); Value += Math.Sign(e.Delta); }
        protected override bool IsInputKey(Keys k) { return k == Keys.Left || k == Keys.Right || k == Keys.Up || k == Keys.Down || base.IsInputKey(k); }
        protected override void OnGotFocus(EventArgs e) { base.OnGotFocus(e); Invalidate(); }
        protected override void OnLostFocus(EventArgs e) { base.OnLostFocus(e); Invalidate(); }

        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            if (e.KeyCode == Keys.Left || e.KeyCode == Keys.Down) Value--;
            else if (e.KeyCode == Keys.Right || e.KeyCode == Keys.Up) Value++;
            else if (e.KeyCode == Keys.Home) Value = Minimum;
            else if (e.KeyCode == Keys.End) Value = Maximum;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            Theme.Smooth(g);
            float y = Height / 2f, x = End + (Width - 2 * End) * (_value - Minimum) / Math.Max(1, Maximum - Minimum), t = Theme.S(3);
            double faded = Enabled ? 1 : 0.4;
            using (SolidBrush b = new SolidBrush(Theme.A(Theme.Rgb(0x3B2552), faded))) Theme.Box(g, new RectangleF(End, y - t, Width - 2 * End, 2 * t), 3, b, Color.Transparent, 0);
            if (x > End + 1) using (SolidBrush b = new SolidBrush(Theme.A(Theme.Rgb(0xFF7A2F), faded))) Theme.Box(g, new RectangleF(End, y - t, x - End, 2 * t), 3, b, Color.Transparent, 0);
            RectangleF thumb = new RectangleF(x - Theme.S(8), y - Theme.S(8), Theme.S(16), Theme.S(16));
            if (Enabled) Theme.Halo(g, thumb, 8, Theme.Pink, Focused ? 0.9 : 0.5, 3);
            using (SolidBrush b = new SolidBrush(Enabled ? Color.White : Theme.Rgb(0x8A78A0))) g.FillEllipse(b, thumb);
        }
    }

    /// La barre de progression ; `Marquee` : une lueur qui passe, quand la durée n'est pas connue.
    sealed class NeonBar : Drawn
    {
        private readonly System.Windows.Forms.Timer _timer = new System.Windows.Forms.Timer { Interval = 40 };
        private int _value;
        private float _at;
        private ProgressBarStyle _style = ProgressBarStyle.Blocks;

        public NeonBar(int width)
        {
            Size = new Size(Theme.S(width), Theme.S(8));
            TabStop = false;
            AccessibleRole = AccessibleRole.ProgressBar;
            _timer.Tick += (s, e) => { _at = (_at + 0.02f) % 1f; Invalidate(); };
        }

        public int Value { get { return _value; } set { _value = Math.Max(0, Math.Min(100, value)); Invalidate(); } }
        public ProgressBarStyle Style { get { return _style; } set { _style = value; Run(); Invalidate(); } }

        private void Run() { _timer.Enabled = Visible && _style == ProgressBarStyle.Marquee && !IsDisposed; }
        protected override void OnVisibleChanged(EventArgs e) { base.OnVisibleChanged(e); Run(); }
        protected override void Dispose(bool disposing) { if (disposing) _timer.Dispose(); base.Dispose(disposing); }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            Theme.Smooth(g);
            RectangleF all = ClientRectangle;
            using (SolidBrush b = new SolidBrush(Theme.Rgb(0x2A1640))) Theme.Box(g, all, 4, b, Color.Transparent, 0);
            RectangleF part = _style == ProgressBarStyle.Marquee ? new RectangleF(all.Width * (_at * 1.3f - 0.3f), 0, all.Width * 0.3f, all.Height) : new RectangleF(0, 0, all.Width * _value / 100f, all.Height);
            if (part.Width < 2) return;
            using (LinearGradientBrush b = new LinearGradientBrush(RectangleF.Inflate(all, 1, 1), Color.Black, Color.Black, LinearGradientMode.Horizontal))
            {
                b.InterpolationColors = new ColorBlend { Colors = new[] { Theme.Pink, Theme.Rgb(0xFF7A2F), Theme.Rgb(0xFFD24A) }, Positions = new[] { 0f, 0.5f, 1f } };
                using (GraphicsPath clip = Theme.Round(all, Theme.S(4))) g.SetClip(clip);
                Theme.Box(g, part, 4, b, Color.Transparent, 0);
                g.ResetClip();
            }
        }
    }

    /// Une liste de cases à cocher sombre.
    sealed class NeonList : CheckedListBox
    {
        public NeonList(int width, int height)
        {
            CheckOnClick = true;
            IntegralHeight = false;
            BorderStyle = BorderStyle.None;
            BackColor = Theme.Field;
            ForeColor = Theme.Ink;
            Font = Theme.Body(13.5);
            Size = new Size(Theme.S(width), Theme.S(height));
            Margin = Theme.Pad(0, 6, 0, 8);
        }

        public override int ItemHeight { get { return Theme.S(23); } set { } }
        protected override void OnHandleCreated(EventArgs e) { base.OnHandleCreated(e); Theme.DarkScroll(Handle); }

        protected override void OnDrawItem(DrawItemEventArgs e)
        {
            if (e.Index < 0 || e.Index >= Items.Count) return;
            Graphics g = e.Graphics;
            bool on = GetItemChecked(e.Index), here = (e.State & DrawItemState.Selected) != 0 && Focused;
            using (SolidBrush b = new SolidBrush(here ? Theme.Rgb(0x35104A) : BackColor)) g.FillRectangle(b, e.Bounds);
            GraphicsState s = g.Save();
            Theme.Smooth(g);
            float side = Theme.S(14);
            RectangleF m = new RectangleF(e.Bounds.X + Theme.S(6), e.Bounds.Y + (e.Bounds.Height - side) / 2f, side, side);
            using (SolidBrush fill = new SolidBrush(on ? Theme.Pink : Theme.Field)) Theme.Box(g, m, 4, fill, Theme.Pink, 1.6);
            if (on) using (Pen tick = new Pen(Color.White, 1.8f * Theme.K) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round })
                g.DrawLines(tick, new[] { new PointF(m.X + side * 0.25f, m.Y + side * 0.53f), new PointF(m.X + side * 0.43f, m.Y + side * 0.71f), new PointF(m.X + side * 0.76f, m.Y + side * 0.31f) });
            Theme.Say(g, GetItemText(Items[e.Index]), Font, ForeColor, new Rectangle(e.Bounds.X + Theme.S(28), e.Bounds.Y, e.Bounds.Width - Theme.S(32), e.Bounds.Height), false, true);
            g.Restore(s);
        }
    }

    /// Le signe d'un message : information, attention ou erreur.
    sealed class Badge : Drawn
    {
        private readonly MessageBoxIcon _icon;

        public Badge(MessageBoxIcon icon)
        {
            _icon = icon;
            Size = new Size(Theme.S(48), Theme.S(48));
            TabStop = false;
            AccessibleRole = AccessibleRole.Graphic;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            Theme.Smooth(g);
            Color c = _icon == MessageBoxIcon.Warning ? Theme.Warn : _icon == MessageBoxIcon.Error ? Theme.Bad : Theme.Pink;
            RectangleF r = RectangleF.Inflate(ClientRectangle, -Theme.S(6), -Theme.S(6));
            Theme.Halo(g, r, 18, c, 0.45, 5);
            using (SolidBrush b = new SolidBrush(Theme.Night)) Theme.Box(g, r, 18, b, c, 2.5);
            float x = r.X + r.Width / 2, y = r.Y + r.Height / 2, k = Theme.K;
            using (Pen p = new Pen(Color.White, 3.4f * k) { StartCap = LineCap.Round, EndCap = LineCap.Round })
            using (SolidBrush b = new SolidBrush(Color.White))
                if (_icon == MessageBoxIcon.Error)
                {
                    g.DrawLine(p, x - 5.5f * k, y - 5.5f * k, x + 5.5f * k, y + 5.5f * k);
                    g.DrawLine(p, x + 5.5f * k, y - 5.5f * k, x - 5.5f * k, y + 5.5f * k);
                }
                else
                {
                    // « ! », ou le même signe retourné pour « i ».
                    float up = _icon == MessageBoxIcon.Warning ? 1 : -1;
                    g.DrawLine(p, x, y - 7.5f * k * up, x, y + 1.5f * k * up);
                    g.FillEllipse(b, x - 2.1f * k, y + 7.2f * k * up - 2.1f * k, 4.2f * k, 4.2f * k);
                }
        }
    }

    /// L'arbre sombre des dossiers ; image 0 : un dossier, 1 : un disque.
    sealed class FolderTree : TreeView
    {
        public FolderTree(int width, int height)
        {
            BorderStyle = BorderStyle.None;
            BackColor = Theme.Field;
            ForeColor = Theme.Ink;
            LineColor = Theme.FieldEdge;
            Font = Theme.Body(13.5);
            ItemHeight = Theme.S(25);
            Indent = Theme.S(20);
            ShowLines = false;
            HideSelection = false;
            DrawMode = TreeViewDrawMode.OwnerDrawText;
            DoubleBuffered = true;
            Size = new Size(Theme.S(width), Theme.S(height));
            Margin = Theme.Pad(0, 6, 0, 6);
            int side = Theme.S(16);
            ImageList = new ImageList { ImageSize = new Size(side, side), ColorDepth = ColorDepth.Depth32Bit };
            ImageList.Images.Add(Picture(side, false));
            ImageList.Images.Add(Picture(side, true));
        }

        private static Bitmap Picture(int side, bool disk)
        {
            Bitmap b = new Bitmap(side, side);
            float k = side / 16f;
            using (Graphics g = Graphics.FromImage(b))
            using (GraphicsPath body = Theme.Round(disk ? new RectangleF(1 * k, 5 * k, 14 * k, 7 * k) : new RectangleF(1 * k, 4 * k, 14 * k, 10 * k), 2 * k))
            using (GraphicsPath tab = Theme.Round(new RectangleF(1 * k, 2 * k, 7 * k, 5 * k), 1.5f * k))
            using (SolidBrush fill = new SolidBrush(disk ? Theme.FieldEdge : Theme.Rgb(0xFFB43A)))
            using (SolidBrush light = new SolidBrush(Theme.Good))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                if (!disk) g.FillPath(fill, tab);
                g.FillPath(fill, body);
                if (disk) g.FillEllipse(light, 11 * k, 7.3f * k, 2.4f * k, 2.4f * k);
            }
            return b;
        }

        protected override void OnHandleCreated(EventArgs e) { base.OnHandleCreated(e); Theme.DarkScroll(Handle); }

        protected override void OnDrawNode(DrawTreeNodeEventArgs e)
        {
            if (e.Bounds.Height < 1 || e.Bounds.Width < 1) return;
            Rectangle r = new Rectangle(e.Bounds.X, e.Bounds.Y, Theme.MeasureSay(e.Node.Text, Font, 0).Width + Theme.S(10), e.Bounds.Height);
            bool on = e.Node == SelectedNode;
            // Windows grise la ligne choisie sous son icône : l'icône est repeinte.
            int side = ImageList.ImageSize.Width, left = e.Bounds.X - side - 4;
            using (SolidBrush b = new SolidBrush(BackColor)) e.Graphics.FillRectangle(b, left, r.Y, r.X - left, r.Height);
            ImageList.Draw(e.Graphics, e.Bounds.X - side - 3, r.Y + (r.Height - side) / 2, Math.Max(0, e.Node.ImageIndex));
            using (SolidBrush b = new SolidBrush(on ? Theme.Rgb(0x8A1F66) : BackColor)) e.Graphics.FillRectangle(b, r);
            Theme.Say(e.Graphics, e.Node.Text, Font, on ? Color.White : ForeColor, new RectangleF(r.X + Theme.S(4), r.Y, r.Width - Theme.S(4), r.Height), false, true);
        }
    }
}
