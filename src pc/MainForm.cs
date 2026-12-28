using System;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace FlaminGif
{
    internal sealed partial class MainForm : Form
    {
        private bool ffmpegReady;
        private bool busy;
        private List<Announcement> announcements = new List<Announcement>();
        private string sourcePath;
        private VideoInfo info;
        private string resultPath;
        private string tempRoot;
        private readonly System.Collections.Generic.List<string> tempDirs =
            new System.Collections.Generic.List<string>();
        private Converter converter;
        private MemoryStream previewStream;
        private Image backgroundImage;
        private MemoryStream backgroundStream;
        private EventHandler backgroundFrameHandler;
        private bool backgroundAnimated;
        private Bitmap backgroundFrameCache;
        private Size backgroundFrameCacheSize;
        private int backgroundFrameVersion;
        private int backgroundFrameRendered = -1;
        private double backgroundFrameAlpha = -1;
        private bool movingWindow;
        private int lastBackgroundFrameTick;
        private string appliedBackgroundPath;
        private Color appliedBackgroundColor = Color.Empty;
        private int lastReportTick;
        private System.Windows.Forms.Timer themeTimer;
        private System.Windows.Forms.Timer shimmerTimer;
        private float shimmerPhase;
        private CreditsForm credits;

        public MainForm()
        {
            string setting = LoadThemeSetting();
            if (setting.Length == 0 || setting == "auto") Ui.SetThemeAuto(DateTime.Now);
            else Ui.SetTheme(setting);
            BuildUi();
            BackgroundSettings.Load();
            SetupBackground();
            EnableDrop(this);
            FormClosing += delegate { Shutdown(); };
            UpdateActions();

            // Если программа открыта в ночь смены сезона или в окне GTA 6,
            // тема переключится сама — без перезапуска.
            themeTimer = new System.Windows.Forms.Timer();
            themeTimer.Interval = 60000;
            themeTimer.Tick += delegate { RefreshScheduledTheme(); };
            themeTimer.Start();

            // Переливающаяся полоска в теме Gamesense.
            shimmerTimer = new System.Windows.Forms.Timer();
            shimmerTimer.Interval = 40;
            shimmerTimer.Tick += delegate { ShimmerTick(); };
            UpdateShimmer();
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            ApplyTitleBarTheme();
        }

        private const int WM_ENTERSIZEMOVE = 0x0231;
        private const int WM_EXITSIZEMOVE = 0x0232;

        protected override void WndProc(ref Message m)
        {
            if (m.Msg == WM_ENTERSIZEMOVE)
            {
                // Пока окно тащат/растягивают, не гоняем кадры GIF:
                // фон ведёт себя как статичная картинка.
                movingWindow = true;
            }
            else if (m.Msg == WM_EXITSIZEMOVE)
            {
                movingWindow = false;
                lastBackgroundFrameTick = 0;
                System.Threading.Interlocked.Increment(ref backgroundFrameVersion);
                Invalidate();
            }
            base.WndProc(ref m);
        }

        protected override void OnPaintBackground(PaintEventArgs e)
        {
            base.OnPaintBackground(e);
            Graphics g = e.Graphics;

            if (Ui.Gamesense) Ui.DrawCarbon(g, ClientRectangle);
            if (Ui.Summer)
            {
                Rectangle sky = ClientRectangle;
                if (sky.Width > 0 && sky.Height > 0)
                {
                    using (LinearGradientBrush beach = new LinearGradientBrush(sky,
                        Color.FromArgb(44, 49, 88), Color.FromArgb(20, 44, 67), 90f))
                    {
                        ColorBlend blend = new ColorBlend(7);
                        blend.Colors = new Color[]
                        {
                            Color.FromArgb(44, 49, 88),
                            Color.FromArgb(91, 61, 105),
                            Color.FromArgb(169, 82, 116),
                            Color.FromArgb(229, 128, 119),
                            Color.FromArgb(245, 174, 122),
                            Color.FromArgb(42, 79, 101),
                            Color.FromArgb(20, 44, 67)
                        };
                        blend.Positions = new float[] { 0f, 0.24f, 0.43f, 0.57f, 0.66f, 0.675f, 1f };
                        beach.InterpolationColors = blend;
                        g.FillRectangle(beach, sky);
                    }
                    float sunX = ClientSize.Width * 0.73f;
                    float horizonY = ClientSize.Height * 0.675f;
                    RectangleF glow = new RectangleF(sunX - Ui.P(88), horizonY - Ui.P(88),
                        Ui.P(176), Ui.P(176));
                    using (GraphicsPath path = new GraphicsPath())
                    {
                        path.AddEllipse(glow);
                        using (PathGradientBrush halo = new PathGradientBrush(path))
                        {
                            halo.CenterColor = Color.FromArgb(70, 255, 177, 123);
                            halo.SurroundColors = new Color[] { Color.FromArgb(0, 255, 177, 123) };
                            g.FillPath(halo, path);
                        }
                    }
                    float sunRadius = Ui.P(37);
                    using (SolidBrush sun = new SolidBrush(Color.FromArgb(232, 255, 195, 137)))
                    {
                        g.FillEllipse(sun, sunX - sunRadius, horizonY - sunRadius,
                            sunRadius * 2f, sunRadius * 2f);
                    }
                    using (SolidBrush sea = new SolidBrush(Color.FromArgb(48, 21, 48, 67)))
                    {
                        g.FillRectangle(sea, 0, horizonY, ClientSize.Width,
                            ClientSize.Height - horizonY);
                    }
                    Ui.DrawWave(g, ClientSize.Width * 0.48f, horizonY + Ui.P(36),
                        Ui.P(280), Ui.P(12), Color.FromArgb(83, 255, 183, 143));
                    Ui.DrawWave(g, ClientSize.Width * 0.59f, horizonY + Ui.P(78),
                        Ui.P(250), Ui.P(9), Color.FromArgb(60, 170, 199, 205));
                    Ui.DrawWave(g, ClientSize.Width * 0.43f, ClientSize.Height - Ui.P(28),
                        Ui.P(310), Ui.P(12), Color.FromArgb(50, 153, 194, 207));
                }
            }
            else if (Ui.Halloween || Ui.Sakura || Ui.NewYear)
            {
                DrawSeasonBackdrop(g);
            }

            if (Ui.Gta6)
            {
                // Большое мягкое свечение: гаснет во все стороны, без обрыва
                // на краях окна и под шапкой.
                using (GraphicsPath halo = new GraphicsPath())
                {
                    halo.AddEllipse(new Rectangle(
                        -ClientSize.Width / 3, -Ui.P(52),
                        ClientSize.Width * 4 / 3, Ui.P(172)));
                    using (PathGradientBrush brush = new PathGradientBrush(halo))
                    {
                        brush.CenterColor = Color.FromArgb(30, 255, 79, 163);
                        brush.SurroundColors = new Color[] { Color.Transparent };
                        brush.CenterPoint = new PointF(
                            ClientSize.Width * 0.60f, Ui.P(2));
                        g.FillPath(brush, halo);
                    }
                }
                using (GraphicsPath halo = new GraphicsPath())
                {
                    halo.AddEllipse(new Rectangle(
                        ClientSize.Width / 4, -Ui.P(52),
                        ClientSize.Width, Ui.P(156)));
                    using (PathGradientBrush brush = new PathGradientBrush(halo))
                    {
                        brush.CenterColor = Color.FromArgb(26, 255, 158, 66);
                        brush.SurroundColors = new Color[] { Color.Transparent };
                        brush.CenterPoint = new PointF(
                            ClientSize.Width * 0.88f, Ui.P(2));
                        g.FillPath(brush, halo);
                    }
                }

                Rectangle line = new Rectangle(0, 0, ClientSize.Width, Math.Max(2, Ui.P(2)));
                using (LinearGradientBrush brush = Ui.GtaGradient(line, 0f))
                {
                    ColorBlend blend = new ColorBlend(4);
                    blend.Colors = new Color[]
                    {
                        Color.FromArgb(0, 96, 92, 240),
                        Color.FromArgb(255, 255, 79, 163),
                        Color.FromArgb(255, 255, 158, 66),
                        Color.FromArgb(0, 255, 158, 66)
                    };
                    blend.Positions = new float[] { 0f, 0.22f, 0.78f, 1f };
                    brush.InterpolationColors = blend;
                    g.FillRectangle(brush, line);
                }
            }

            if (Ui.Gamesense)
            {
                Rectangle strip = new Rectangle(0, 0, ClientSize.Width,
                    Math.Max(3, Ui.P(3)));
                using (LinearGradientBrush brush = Ui.RainbowBrush(strip, shimmerPhase, 10))
                {
                    g.FillRectangle(brush, strip);
                }
            }

            if (Ui.Holiday) DrawHolidayDecorations(g);
            else if (Ui.Sakura) DrawSakuraDecorations(g);
            else if (Ui.Summer) DrawSummerDecorations(g);

            double alpha = BackgroundSettings.BackgroundOpacity;
            if (backgroundImage != null && alpha > 0.001)
            {
                if (backgroundAnimated && !movingWindow &&
                    backgroundFrameVersion != backgroundFrameRendered)
                {
                    // ImageAnimator only marks the frame as changed; the active
                    // frame advances when UpdateFrames is called during paint.
                    try { ImageAnimator.UpdateFrames(backgroundImage); } catch { }
                }

                // Scale the current GIF frame once and reuse it. Without this,
                // every window move re-scales the whole image and the UI lags.
                EnsureBackgroundFrameCache();
                if (backgroundFrameCache != null)
                {
                    g.DrawImageUnscaled(backgroundFrameCache, 0, 0);
                }
                else if (alpha >= 0.999)
                {
                    g.DrawImage(backgroundImage, ClientRectangle);
                }
                else
                {
                    ColorMatrix matrix = new ColorMatrix();
                    matrix.Matrix33 = (float)alpha;
                    using (ImageAttributes attributes = new ImageAttributes())
                    {
                        attributes.SetColorMatrix(matrix, ColorMatrixFlag.Default,
                            ColorAdjustType.Bitmap);
                        g.DrawImage(backgroundImage, ClientRectangle, 0, 0,
                            backgroundImage.Width, backgroundImage.Height,
                            GraphicsUnit.Pixel, attributes);
                    }
                }
            }
            else if (BackgroundSettings.FillColor.HasValue && alpha > 0.001)
            {
                Color color = BackgroundSettings.FillColor.Value;
                if (alpha < 0.999)
                {
                    color = Color.FromArgb((int)Math.Round(255 * alpha), color);
                }
                using (SolidBrush brush = new SolidBrush(color))
                {
                    g.FillRectangle(brush, ClientRectangle);
                }
            }
        }

        private void DrawSeasonBackdrop(Graphics g)
        {
            Rectangle bounds = ClientRectangle;
            if (bounds.Width <= 0 || bounds.Height <= 0) return;
            g.SmoothingMode = SmoothingMode.AntiAlias;

            if (Ui.Halloween)
            {
                using (LinearGradientBrush sky = new LinearGradientBrush(bounds,
                    Color.FromArgb(24, 21, 39), Color.FromArgb(42, 23, 43), 90f))
                {
                    ColorBlend blend = new ColorBlend(4);
                    blend.Colors = new Color[]
                    {
                        Color.FromArgb(21, 20, 38), Color.FromArgb(54, 35, 67),
                        Color.FromArgb(105, 50, 67), Color.FromArgb(28, 20, 37)
                    };
                    blend.Positions = new float[] { 0f, 0.38f, 0.70f, 1f };
                    sky.InterpolationColors = blend;
                    g.FillRectangle(sky, bounds);
                }

                float moonX = Width * 0.79f;
                float moonY = Height * 0.30f;
                float moonR = Ui.P(44);
                RectangleF haloRect = new RectangleF(moonX - Ui.P(100), moonY - Ui.P(100),
                    Ui.P(200), Ui.P(200));
                using (GraphicsPath path = new GraphicsPath())
                {
                    path.AddEllipse(haloRect);
                    using (PathGradientBrush halo = new PathGradientBrush(path))
                    {
                        halo.CenterColor = Color.FromArgb(48, 255, 160, 83);
                        halo.SurroundColors = new Color[] { Color.FromArgb(0, 255, 160, 83) };
                        g.FillPath(halo, path);
                    }
                }
                using (SolidBrush moon = new SolidBrush(Color.FromArgb(224, 255, 197, 133)))
                    g.FillEllipse(moon, moonX - moonR, moonY - moonR, moonR * 2f, moonR * 2f);

                using (GraphicsPath hill = new GraphicsPath())
                {
                    hill.AddLine(0, Height * 0.78f, Width * 0.16f, Height * 0.70f);
                    hill.AddBezier(Width * 0.16f, Height * 0.70f, Width * 0.34f, Height * 0.84f,
                        Width * 0.50f, Height * 0.69f, Width * 0.68f, Height * 0.77f);
                    hill.AddBezier(Width * 0.68f, Height * 0.77f, Width * 0.81f, Height * 0.67f,
                        Width * 0.90f, Height * 0.82f, Width, Height * 0.73f);
                    hill.AddLine(Width, Height * 0.73f, Width, Height);
                    hill.AddLine(Width, Height, 0, Height);
                    hill.CloseFigure();
                    using (SolidBrush ground = new SolidBrush(Color.FromArgb(100, 17, 15, 29)))
                        g.FillPath(ground, hill);
                }

                float houseX = Width * 0.77f;
                float houseY = Height * 0.64f;
                float houseW = Ui.P(76);
                float houseH = Ui.P(94);
                PointF[] roof = new PointF[]
                {
                    new PointF(houseX - Ui.P(12), houseY + Ui.P(25)),
                    new PointF(houseX + houseW * 0.5f, houseY - Ui.P(18)),
                    new PointF(houseX + houseW + Ui.P(12), houseY + Ui.P(25))
                };
                using (SolidBrush silhouette = new SolidBrush(Color.FromArgb(155, 17, 14, 26)))
                {
                    g.FillPolygon(silhouette, roof);
                    g.FillRectangle(silhouette, houseX, houseY + Ui.P(20), houseW, houseH);
                }
                using (SolidBrush window = new SolidBrush(Color.FromArgb(160, 255, 150, 68)))
                {
                    g.FillRectangle(window, houseX + Ui.P(15), houseY + Ui.P(42), Ui.P(12), Ui.P(18));
                    g.FillRectangle(window, houseX + Ui.P(49), houseY + Ui.P(42), Ui.P(12), Ui.P(18));
                }
            }
            else if (Ui.Sakura)
            {
                using (LinearGradientBrush dawn = new LinearGradientBrush(bounds,
                    Color.FromArgb(31, 24, 48), Color.FromArgb(44, 27, 45), 90f))
                {
                    ColorBlend blend = new ColorBlend(5);
                    blend.Colors = new Color[]
                    {
                        Color.FromArgb(28, 25, 48), Color.FromArgb(48, 30, 56),
                        Color.FromArgb(81, 39, 61), Color.FromArgb(48, 28, 49),
                        Color.FromArgb(25, 25, 45)
                    };
                    blend.Positions = new float[] { 0f, 0.34f, 0.58f, 0.80f, 1f };
                    dawn.InterpolationColors = blend;
                    g.FillRectangle(dawn, bounds);
                }

                float sunX = Width * 0.75f;
                float sunY = Height * 0.33f;
                float sunR = Ui.P(62);
                using (SolidBrush glow = new SolidBrush(Color.FromArgb(24, 237, 110, 157)))
                    g.FillEllipse(glow, sunX - Ui.P(100), sunY - Ui.P(100), Ui.P(200), Ui.P(200));
                using (SolidBrush sun = new SolidBrush(Color.FromArgb(68, 255, 190, 207)))
                    g.FillEllipse(sun, sunX - sunR, sunY - sunR, sunR * 2f, sunR * 2f);

                using (Pen branch = new Pen(Color.FromArgb(55, 102, 69, 92), Math.Max(2f, Ui.P(3))))
                {
                    branch.StartCap = LineCap.Round;
                    branch.EndCap = LineCap.Round;
                    branch.LineJoin = LineJoin.Round;
                    g.DrawBezier(branch, new PointF(Width + Ui.P(12), Ui.P(36)),
                        new PointF(Width * 0.87f, Height * 0.16f),
                        new PointF(Width * 0.94f, Height * 0.31f),
                        new PointF(Width * 0.71f, Height * 0.40f));
                    g.DrawBezier(branch, new PointF(Width * 0.89f, Height * 0.22f),
                        new PointF(Width * 0.76f, Height * 0.14f),
                        new PointF(Width * 0.66f, Height * 0.18f),
                        new PointF(Width * 0.59f, Height * 0.11f));
                }
                Ui.DrawBlossom(g, Width * 0.79f, Height * 0.19f, Ui.P(19),
                    Color.FromArgb(105, Ui.Accent), Color.FromArgb(155, 255, 219, 153));
                Ui.DrawBlossom(g, Width * 0.65f, Height * 0.30f, Ui.P(13),
                    Color.FromArgb(82, Ui.Accent), Color.FromArgb(120, 255, 219, 153));
                Ui.DrawPetal(g, Width * 0.58f, Height * 0.46f, Ui.P(10),
                    Color.FromArgb(95, Ui.Accent), 38f);
                Ui.DrawPetal(g, Width * 0.87f, Height * 0.52f, Ui.P(8),
                    Color.FromArgb(78, Ui.Accent), -24f);
            }
            else if (Ui.NewYear)
            {
                using (LinearGradientBrush night = new LinearGradientBrush(bounds,
                    Color.FromArgb(7, 17, 40), Color.FromArgb(16, 43, 69), 90f))
                {
                    ColorBlend blend = new ColorBlend(4);
                    blend.Colors = new Color[]
                    {
                        Color.FromArgb(7, 17, 40), Color.FromArgb(16, 34, 68),
                        Color.FromArgb(22, 57, 82), Color.FromArgb(8, 25, 48)
                    };
                    blend.Positions = new float[] { 0f, 0.40f, 0.72f, 1f };
                    night.InterpolationColors = blend;
                    g.FillRectangle(night, bounds);
                }

                RectangleF auroraBounds = new RectangleF(Width * 0.25f, Height * 0.03f,
                    Width * 0.86f, Height * 0.52f);
                using (GraphicsPath auroraPath = new GraphicsPath())
                {
                    auroraPath.AddEllipse(auroraBounds);
                    using (PathGradientBrush aurora = new PathGradientBrush(auroraPath))
                    {
                        aurora.CenterColor = Color.FromArgb(47, 60, 220, 199);
                        aurora.SurroundColors = new Color[] { Color.FromArgb(0, 60, 220, 199) };
                        g.FillPath(aurora, auroraPath);
                    }
                }
                Ui.DrawWave(g, Width * 0.40f, Height * 0.27f, Width * 0.46f,
                    Ui.P(28), Color.FromArgb(60, 103, 226, 218));

                using (GraphicsPath snowbank = new GraphicsPath())
                {
                    snowbank.AddLine(0, Height * 0.84f, Width * 0.18f, Height * 0.75f);
                    snowbank.AddBezier(Width * 0.18f, Height * 0.75f, Width * 0.36f, Height * 0.87f,
                        Width * 0.54f, Height * 0.72f, Width * 0.71f, Height * 0.82f);
                    snowbank.AddBezier(Width * 0.71f, Height * 0.82f, Width * 0.82f, Height * 0.76f,
                        Width * 0.91f, Height * 0.84f, Width, Height * 0.77f);
                    snowbank.AddLine(Width, Height * 0.77f, Width, Height);
                    snowbank.AddLine(Width, Height, 0, Height);
                    snowbank.CloseFigure();
                    using (SolidBrush snow = new SolidBrush(Color.FromArgb(34, 167, 220, 244)))
                        g.FillPath(snow, snowbank);
                }
                for (int i = 0; i < 15; i++)
                {
                    float x = (float)((i * 97 + 31) % Math.Max(1, Width));
                    float y = (float)((i * 67 + 22) % Math.Max(1, Height));
                    float r = Ui.P(i % 3 == 0 ? 3 : 2);
                    using (SolidBrush flake = new SolidBrush(Color.FromArgb(95, 220, 243, 255)))
                        g.FillEllipse(flake, x, y, r * 2f, r * 2f);
                }
            }
        }

        private void EnsureBackgroundFrameCache()
        {
            if (backgroundImage == null) return;
            Size size = ClientSize;
            if (size.Width <= 0 || size.Height <= 0) return;
            double alpha = BackgroundSettings.BackgroundOpacity;
            if (backgroundFrameCache != null &&
                backgroundFrameCacheSize == size &&
                backgroundFrameRendered == backgroundFrameVersion &&
                Math.Abs(backgroundFrameAlpha - alpha) <= 0.001)
            {
                return;
            }

            Bitmap next = new Bitmap(size.Width, size.Height);
            using (Graphics cache = Graphics.FromImage(next))
            {
                cache.InterpolationMode = InterpolationMode.HighQualityBilinear;
                cache.PixelOffsetMode = PixelOffsetMode.HighQuality;
                cache.CompositingQuality = CompositingQuality.HighQuality;
                Rectangle target = new Rectangle(0, 0, size.Width, size.Height);
                if (alpha >= 0.999)
                {
                    cache.DrawImage(backgroundImage, target);
                }
                else
                {
                    // Прозрачность запекаем в кэш, чтобы при перемещении окна
                    // не считать ColorMatrix для всего кадра каждый раз.
                    ColorMatrix matrix = new ColorMatrix();
                    matrix.Matrix33 = (float)alpha;
                    using (ImageAttributes attributes = new ImageAttributes())
                    {
                        attributes.SetColorMatrix(matrix, ColorMatrixFlag.Default,
                            ColorAdjustType.Bitmap);
                        cache.DrawImage(backgroundImage, target, 0, 0,
                            backgroundImage.Width, backgroundImage.Height,
                            GraphicsUnit.Pixel, attributes);
                    }
                }
            }

            Bitmap previous = backgroundFrameCache;
            backgroundFrameCache = next;
            backgroundFrameCacheSize = size;
            backgroundFrameRendered = backgroundFrameVersion;
            backgroundFrameAlpha = alpha;
            if (previous != null) previous.Dispose();
        }

        private void DisposeBackgroundFrameCache()
        {
            if (backgroundFrameCache != null)
            {
                backgroundFrameCache.Dispose();
                backgroundFrameCache = null;
            }
            backgroundFrameCacheSize = Size.Empty;
            backgroundFrameVersion = 0;
            backgroundFrameRendered = -1;
            backgroundFrameAlpha = -1;
        }

        private void ShimmerTick()
        {
            if (!Ui.Gamesense)
            {
                shimmerTimer.Stop();
                return;
            }
            shimmerPhase += 0.015f;
            if (shimmerPhase >= 1f) shimmerPhase -= 1f;
            Invalidate(new Rectangle(0, 0, ClientSize.Width,
                Math.Max(6, Ui.P(8))));
        }

        private void UpdateShimmer()
        {
            if (shimmerTimer == null) return;
            if (Ui.Gamesense)
            {
                if (!shimmerTimer.Enabled) shimmerTimer.Start();
            }
            else
            {
                shimmerTimer.Stop();
            }
            Invalidate(new Rectangle(0, 0, ClientSize.Width,
                Math.Max(6, Ui.P(8))));
        }

        /// <summary>Сезонные украшения в свободной части шапки.</summary>
        private void DrawHolidayDecorations(Graphics g)
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;

            if (Ui.NewYear)
            {
                Ui.DrawSnowflake(g, Ui.P(386), Ui.P(20), Ui.P(12),
                    Color.FromArgb(150, Ui.Accent), Math.Max(1.3f, Ui.P(1.6)));
                Ui.DrawSnowflake(g, Ui.P(432), Ui.P(50), Ui.P(16),
                    Color.FromArgb(160, Ui.Accent), Math.Max(1.4f, Ui.P(1.7)));
                Ui.DrawSnowflake(g, Ui.P(480), Ui.P(16), Ui.P(9),
                    Color.FromArgb(130, Ui.Accent), Math.Max(1.1f, Ui.P(1.3)));
                Ui.DrawSnowflake(g, Ui.P(530), Ui.P(54), Ui.P(12),
                    Color.FromArgb(140, Ui.Accent), Math.Max(1.2f, Ui.P(1.4)));
                Ui.DrawSnowflake(g, Ui.P(580), Ui.P(20), Ui.P(10),
                    Color.FromArgb(125, Ui.Accent), Math.Max(1.1f, Ui.P(1.3)));
                Ui.DrawSnowflake(g, Ui.P(630), Ui.P(50), Ui.P(13),
                    Color.FromArgb(145, Ui.Accent), Math.Max(1.2f, Ui.P(1.5)));
                Ui.DrawSnowflake(g, Ui.P(672), Ui.P(14), Ui.P(8),
                    Color.FromArgb(115, Ui.Accent), Math.Max(1f, Ui.P(1.2)));
                return;
            }

            Rectangle pumpkin = new Rectangle(
                Ui.P(392), Ui.P(6), Ui.P(34), Ui.P(30));
            Ui.DrawPumpkin(g, pumpkin,
                Color.FromArgb(170, Ui.Accent), Ui.Bg);
            Ui.DrawLeaf(g, Ui.P(442), Ui.P(46), Ui.P(18),
                Color.FromArgb(165, Ui.Accent), -28f);
            Ui.DrawLeaf(g, Ui.P(492), Ui.P(14), Ui.P(13),
                Color.FromArgb(145, Ui.Accent), 40f);
            Ui.DrawLeaf(g, Ui.P(542), Ui.P(48), Ui.P(15),
                Color.FromArgb(155, Ui.Accent), 18f);
            Ui.DrawLeaf(g, Ui.P(592), Ui.P(18), Ui.P(11),
                Color.FromArgb(135, Ui.Accent), 56f);
            Ui.DrawLeaf(g, Ui.P(642), Ui.P(46), Ui.P(13),
                Color.FromArgb(150, Ui.Accent), -64f);
            Ui.DrawLeaf(g, Ui.P(678), Ui.P(16), Ui.P(9),
                Color.FromArgb(120, Ui.Accent), 20f);
            Ui.DrawLeaf(g, Ui.P(366), Ui.P(52), Ui.P(10),
                Color.FromArgb(120, Ui.Accent), 60f);
        }

        /// <summary>Весенние лепестки сакуры в свободной части шапки.</summary>
        private void DrawSakuraDecorations(Graphics g)
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;

            Ui.DrawBlossom(g, Ui.P(396), Ui.P(22), Ui.P(11),
                Color.FromArgb(200, Ui.Accent), Color.FromArgb(220, 255, 224, 140));
            Ui.DrawPetal(g, Ui.P(440), Ui.P(50), Ui.P(10),
                Color.FromArgb(175, Ui.Accent), -28f);
            Ui.DrawPetal(g, Ui.P(486), Ui.P(16), Ui.P(8),
                Color.FromArgb(155, Ui.Accent), 36f);
            Ui.DrawPetal(g, Ui.P(532), Ui.P(52), Ui.P(11),
                Color.FromArgb(165, Ui.Accent), -52f);
            Ui.DrawPetal(g, Ui.P(578), Ui.P(20), Ui.P(9),
                Color.FromArgb(145, Ui.Accent), 18f);
            Ui.DrawPetal(g, Ui.P(624), Ui.P(50), Ui.P(10),
                Color.FromArgb(160, Ui.Accent), 60f);
            Ui.DrawPetal(g, Ui.P(666), Ui.P(14), Ui.P(7),
                Color.FromArgb(135, Ui.Accent), -20f);
        }

        /// <summary>Летнее солнце, чайки и волны в шапке.</summary>
        private void DrawSummerDecorations(Graphics g)
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;

            Ui.DrawSun(g, Ui.P(404), Ui.P(24), Ui.P(10),
                Color.FromArgb(190, Ui.Accent));
            Ui.DrawGull(g, Ui.P(452), Ui.P(22), Ui.P(12),
                Color.FromArgb(170, Ui.Accent));
            Ui.DrawGull(g, Ui.P(508), Ui.P(12), Ui.P(9),
                Color.FromArgb(145, Ui.Accent));
            Ui.DrawGull(g, Ui.P(552), Ui.P(30), Ui.P(10),
                Color.FromArgb(155, Ui.Accent));
            Ui.DrawWave(g, Ui.P(596), Ui.P(46), Ui.P(54), Ui.P(9),
                Color.FromArgb(160, Ui.Accent));
            Ui.DrawWave(g, Ui.P(650), Ui.P(24), Ui.P(34), Ui.P(7),
                Color.FromArgb(135, Ui.Accent));
        }

        /* --------------------------------------------------------------- Тема */

        private static string LoadThemeSetting()
        {
            string setting = AppSettings.Get("theme", "auto").Trim().ToLowerInvariant();
            return setting.Length == 0 ? "auto" : setting;
        }

        private void SaveTheme()
        {
            AppSettings.Set("theme", Ui.AutoTheme ? "auto" : Ui.ThemeName);
        }

        private void RefreshScheduledTheme()
        {
            // Сезонную тему и GTA 6 включаем только в режиме «Авто».
            // Если пользователь выбрал свою тему, её не трогаем.
            if (!Ui.AutoTheme) return;
            if (Ui.RefreshAutoTheme(DateTime.Now)) ApplyThemeNow();
        }

        private void ApplyThemeNow()
        {
            Ui.ApplyTheme(this);
            ApplyTitleBarTheme();
            UpdateShimmer();
            Invalidate(true);
        }

        private void ApplyThemeChoice(string name)
        {
            if (name == "auto") Ui.SetThemeAuto(DateTime.Now);
            else Ui.SetTheme(name);
            SaveTheme();
            ApplyThemeNow();
        }

        private void OpenSettings()
        {
            using (SettingsForm dialog = new SettingsForm(ApplyThemeChoice))
            {
                dialog.ShowDialog(this);
            }
            ApplyThemeNow();
        }

        private void ApplyTitleBarTheme()
        {
            if (!IsHandleCreated) return;
            Ui.ApplyTitleBar(Handle);
        }

        protected override void OnShown(EventArgs e)
        {
            base.OnShown(e);
            string[] args = Environment.GetCommandLineArgs();
            PrepareFfmpeg();
            if (args.Length > 1 && File.Exists(args[1]))
            {
                LoadVideo(args[1]);
            }
            LoadAnnouncements();
            if (!Program.SelfTestMode) CheckUpdatesOnStart();
        }

        /* ---------------------------------------------------------- Объявления */

        private void LoadAnnouncements()
        {
            if (Program.SelfTestMode) return;
            Task.Factory.StartNew(delegate { return Announcements.Fetch(); })
                .ContinueWith(delegate(Task<List<Announcement>> task)
                {
                    if (IsDisposed || !IsHandleCreated) return;
                    try
                    {
                        BeginInvoke((MethodInvoker)delegate
                        {
                            ApplyAnnouncements(task.Result);
                        });
                    }
                    catch { }
                });
        }

        private void ApplyAnnouncements(List<Announcement> items)
        {
            if (IsDisposed) return;
            announcements = items ?? new List<Announcement>();
            HashSet<string> seen = Announcements.SeenIds();
            int unread = 0;
            for (int i = 0; i < announcements.Count; i++)
            {
                Announcement item = announcements[i];
                if (seen.Contains(item.Id)) continue;
                if (IsOlderOrSameVersion(item.Version, Program.Version)) continue;
                unread++;
            }

            if (bellButton != null)
            {
                bellButton.Badge = unread > 0;
                bellButton.Invalidate();
            }
            if (headerTip != null && bellButton != null)
            {
                headerTip.SetToolTip(bellButton, unread > 0
                    ? (Loc.IsEnglish
                        ? "Announcements · " + unread + " new"
                        : "Объявления · " + unread + " новых")
                    : Loc.T("Объявления"));
            }
        }

        private static bool IsOlderOrSameVersion(string item, string current)
        {
            System.Version a;
            System.Version b;
            if (!System.Version.TryParse(item ?? "", out a)) return false;
            if (!System.Version.TryParse(current ?? "", out b)) return false;
            return a <= b;
        }

        private void ShowAnnouncements()
        {
            List<Announcement> items = announcements ?? new List<Announcement>();
            using (AnnouncementsForm form = new AnnouncementsForm(items))
            {
                form.ShowDialog(this);
            }
            Announcements.MarkSeen(items);
            if (bellButton != null)
            {
                bellButton.Badge = false;
                bellButton.Invalidate();
            }
            if (headerTip != null && bellButton != null)
                headerTip.SetToolTip(bellButton, Loc.T("Объявления"));
        }

        /* ------------------------------------------------------------ Обновления */

        private void CheckUpdatesOnStart()
        {
            Task.Factory.StartNew(delegate
            {
                try { return Updater.Check(); }
                catch { return null; }
            }).ContinueWith(delegate(Task<UpdateInfo> task)
            {
                if (IsDisposed || !IsHandleCreated) return;
                try
                {
                    BeginInvoke((MethodInvoker)delegate { OfferUpdate(task.Result); });
                }
                catch { }
            });
        }

        private void OfferUpdate(UpdateInfo info)
        {
            if (info == null || !info.HasUpdate) return;

            string seen = AppSettings.Get("update.seen", "");
            if (seen == info.Version) return;
            AppSettings.Set("update.seen", info.Version);

            DialogResult answer = MessageBox.Show(this,
                "Доступна новая версия " + info.Version + " (у вас " + Program.Version + ").\n" +
                "Скачать и установить сейчас?",
                Program.AppName, MessageBoxButtons.YesNo, MessageBoxIcon.Information);
            if (answer != DialogResult.Yes) return;

            using (UpdateForm dialog = new UpdateForm(info))
            {
                dialog.ShowDialog(this);
            }
        }

        /* ------------------------------------------------------------ FFmpeg */

        private void PrepareFfmpeg()
        {
            convertButton.Text = "Подготовка…";
            convertButton.Enabled = false;
            Task.Factory.StartNew(delegate { FfmpegBundle.Ensure(); })
                .ContinueWith(delegate(Task t)
                {
                    if (IsDisposed || !IsHandleCreated) return;
                    try
                    {
                        BeginInvoke((MethodInvoker)delegate
                        {
                            convertButton.Text = "Сделать GIF";
                            if (t.IsFaulted)
                            {
                                string msg = t.Exception != null && t.Exception.InnerException != null
                                    ? t.Exception.InnerException.Message
                                    : "неизвестная ошибка";
                                MessageBox.Show(this, "Не удалось подготовить FFmpeg.\n\n" + msg,
                                    Program.AppName, MessageBoxButtons.OK, MessageBoxIcon.Error);
                            }
                            else
                            {
                                ffmpegReady = true;
                            }
                            UpdateActions();
                        });
                    }
                    catch { }
                });
        }

        /* -------------------------------------------------------------- Файл */

        private void PasteFromClipboard()
        {
            if (busy) return;
            try
            {
                if (Clipboard.ContainsImage())
                {
                    using (Image image = Clipboard.GetImage())
                    {
                        if (image == null) return;
                        string dir = Path.Combine(Path.GetTempPath(),
                            "flamingif-paste-" + Guid.NewGuid().ToString("N").Substring(0, 8));
                        Directory.CreateDirectory(dir);
                        tempDirs.Add(dir);
                        string file = Path.Combine(dir, "clipboard.png");
                        using (Bitmap bitmap = new Bitmap(image))
                        {
                            bitmap.Save(file, ImageFormat.Png);
                        }
                        LoadVideo(file);
                        return;
                    }
                }

                if (Clipboard.ContainsFileDropList())
                {
                    StringCollection files = Clipboard.GetFileDropList();
                    foreach (string file in files)
                    {
                        if (File.Exists(file))
                        {
                            LoadVideo(file);
                            return;
                        }
                    }
                }

                if (Clipboard.ContainsText())
                {
                    string text = Clipboard.GetText().Trim();
                    if (text.Length > 0 && File.Exists(text))
                    {
                        LoadVideo(text);
                        return;
                    }
                    if (text.StartsWith("http://", StringComparison.OrdinalIgnoreCase) ||
                        text.StartsWith("https://", StringComparison.OrdinalIgnoreCase))
                    {
                        OpenMediaDownload(false);
                        return;
                    }
                }

                MessageBox.Show(this, "В буфере нет картинки, файла или ссылки.",
                    Program.AppName, MessageBoxButtons.OK, MessageBoxIcon.Information);
            }
            catch (Exception ex)
            {
                MessageBox.Show(this, "Не удалось вставить из буфера.\n\n" + ex.Message,
                    Program.AppName, MessageBoxButtons.OK, MessageBoxIcon.Warning);
            }
        }

        private void CopyResult()
        {
            if (resultPath == null || !File.Exists(resultPath)) return;
            try
            {
                StringCollection files = new StringCollection();
                files.Add(resultPath);
                Clipboard.SetFileDropList(files);
                if (copyButton != null) copyButton.Text = "Скопировано";
            }
            catch (Exception ex)
            {
                MessageBox.Show(this, "Не удалось скопировать GIF.\n\n" + ex.Message,
                    Program.AppName, MessageBoxButtons.OK, MessageBoxIcon.Warning);
            }
        }

        private static bool IsTextInput(Control control)
        {
            while (control != null)
            {
                if (control is TextBoxBase || control is FlatInput) return true;
                ContainerControl container = control as ContainerControl;
                if (container != null && container.ActiveControl != null &&
                    !ReferenceEquals(container.ActiveControl, control))
                {
                    control = container.ActiveControl;
                    continue;
                }
                break;
            }
            return false;
        }

        protected override bool ProcessCmdKey(ref Message msg, Keys keyData)
        {
            if (!IsTextInput(ActiveControl))
            {
                if (keyData == (Keys.Control | Keys.V))
                {
                    PasteFromClipboard();
                    return true;
                }
                if (keyData == (Keys.Control | Keys.C) && resultPath != null)
                {
                    CopyResult();
                    return true;
                }
            }
            return base.ProcessCmdKey(ref msg, keyData);
        }

        private void PickFile()
        {
            if (busy) return;
            using (OpenFileDialog dialog = new OpenFileDialog())
            {
                dialog.Title = "Выберите видео или картинку";
                dialog.Filter = "Видео, картинки и GIF|*.mp4;*.mkv;*.avi;*.mov;*.webm;*.m4v;*.wmv;*.flv;*.mpg;*.mpeg;*.ts;*.mts;*.m2ts;*.3gp;*.ogv;*.gif;*.png;*.jpg;*.jpeg;*.jfif;*.webp;*.bmp;*.tif;*.tiff;*.tga;*.avif|Все файлы|*.*";
                if (dialog.ShowDialog(this) == DialogResult.OK)
                {
                    LoadVideo(dialog.FileName);
                }
            }
        }

        private void OpenGame()
        {
            using (GamesForm games = new GamesForm())
            {
                games.ShowDialog(this);
            }
        }

        private void OpenEditor()
        {
            if (busy) return;
            using (EditorForm editor = new EditorForm())
            {
                editor.ShowDialog(this);
            }
        }

        private void OpenGifTools()
        {
            if (busy) return;
            using (GifToolsForm tools = new GifToolsForm())
            {
                tools.ShowDialog(this);
            }
        }

        private void ShowCredits()
        {
            if (credits != null && !credits.IsDisposed)
            {
                credits.Close();
                credits = null;
            }

            CreditsForm popup = new CreditsForm(infoBadge.InfoText);
            Point anchor = infoBadge.PointToScreen(new Point(infoBadge.Width, 0));
            Rectangle area = Screen.FromControl(infoBadge).WorkingArea;
            int x = Math.Max(area.Left + 8,
                Math.Min(anchor.X + 8, area.Right - popup.Width - 8));
            int y = Math.Max(area.Top + 8, anchor.Y - popup.Height - 8);
            popup.Location = new Point(x, y);
            popup.FormClosed += delegate
            {
                if (credits == popup) credits = null;
            };
            credits = popup;
            popup.Show(this);
        }

        private void LoadVideo(string path)
        {
            if (busy) return;
            FileInfo fi = new FileInfo(path);
            if (!fi.Exists)
            {
                MessageBox.Show(this, "Файл не найден.", Program.AppName,
                    MessageBoxButtons.OK, MessageBoxIcon.Warning);
                return;
            }

            sourcePath = path;
            info = null;
            drop.Selected = true;
            drop.FileName = fi.Name;
            drop.FileMeta = "Читаем файл…  " + Fmt.Size(fi.Length);
            drop.BusyText = "";
            drop.Invalidate();
            UpdateActions();

            string captured = path;
            Task.Factory.StartNew(delegate { return Ffmpeg.Probe(captured); })
                .ContinueWith(delegate(Task<VideoInfo> t)
                {
                    if (IsDisposed || !IsHandleCreated) return;
                    try
                    {
                        BeginInvoke((MethodInvoker)delegate { FinishProbe(captured, t); });
                    }
                    catch { }
                });
        }

        private void FinishProbe(string path, Task<VideoInfo> task)
        {
            if (path != sourcePath) return;
            if (task.IsFaulted)
            {
                info = null;
                startInput.Enabled = true;
                durationInput.Enabled = true;
                fpsInput.Enabled = true;
                startInput.Visible = true;
                durationInput.Visible = true;
                fpsInput.Visible = true;
                startLabel.Visible = true;
                durationLabel.Visible = true;
                fpsLabel.Visible = true;
                imageNote.Visible = false;
                durationInput.Placeholder = "0 — весь клип";
                drop.FileMeta = "Не удалось прочитать файл";
                drop.Invalidate();
                UpdateActions();
                Exception inner = task.Exception != null ? task.Exception.InnerException : null;
                MessageBox.Show(this,
                    inner != null ? inner.Message : "Не удалось прочитать файл.",
                    Program.AppName, MessageBoxButtons.OK, MessageBoxIcon.Warning);
                return;
            }

            info = task.Result;
            UpdateFileMeta();
            bool image = info.IsImage;
            startInput.Enabled = !image;
            durationInput.Enabled = !image;
            fpsInput.Enabled = !image;
            startInput.Visible = !image;
            durationInput.Visible = !image;
            fpsInput.Visible = !image;
            startLabel.Visible = !image;
            durationLabel.Visible = !image;
            fpsLabel.Visible = !image;
            imageNote.Visible = image;
            startInput.Value = image ? "" : "0";
            durationInput.Placeholder = image ? "не используется" : "0 — весь клип";
            durationInput.Value = image ? "" : InputNumber(Math.Min(8.0, info.Duration > 0 ? info.Duration : 8.0));
            UpdateActions();
        }

        private void UpdateFileMeta()
        {
            if (info == null || sourcePath == null) return;
            long bytes = 0;
            try { bytes = new FileInfo(sourcePath).Length; } catch { }
            if (info.IsImage)
            {
                drop.FileMeta = "КАРТИНКА · " + info.Width + "×" + info.Height +
                    (bytes > 0 ? " · " + Fmt.Size(bytes) : "");
            }
            else
            {
                drop.FileMeta = info.Codec.ToUpperInvariant() + " · " + info.Describe() +
                    (bytes > 0 ? " · " + Fmt.Size(bytes) : "");
            }
            drop.Invalidate();
        }

        private static string InputNumber(double value)
        {
            return value.ToString("0.#").Replace(',', '.');
        }

        private void UpdateActions()
        {
            convertButton.Enabled = ffmpegReady && info != null && !busy;
            cancelButton.Visible = busy;
            ditherBayer.Enabled = !busy;
            ditherSierra.Enabled = !busy;
            ditherNone.Enabled = !busy;
            downloadsButton.Enabled = !busy;
            // Игры не используют FFmpeg, поэтому играть можно и во время
            // создания GIF. Редактор и инструменты остаются заблокированы.
            if (gameButton != null) gameButton.Enabled = true;
            if (editorButton != null) editorButton.Enabled = !busy;
            if (limitInput != null) limitInput.Enabled = !busy;
        }

        /* ------------------------------------------------------- Конвертация */

        private void StartConversion()
        {
            if (busy) return;
            if (!ffmpegReady)
            {
                MessageBox.Show(this, "FFmpeg ещё готовится, подождите пару секунд.",
                    Program.AppName, MessageBoxButtons.OK, MessageBoxIcon.Information);
                return;
            }
            if (info == null || sourcePath == null)
            {
                MessageBox.Show(this, "Сначала выберите видео или картинку.", Program.AppName,
                    MessageBoxButtons.OK, MessageBoxIcon.Information);
                return;
            }

            bool imageInput = info.IsImage;

            double start = 0;
            double duration = 0;
            double effective = 0;
            if (!imageInput)
            {
                string startText = startInput.Value.Trim();
                if (startText.Length == 0) start = 0;
                else if (!Fmt.TryNum(startText, out start) || start < 0)
                {
                    ShowFieldError("Начало должно быть числом от 0 секунд.", startInput);
                    return;
                }

                string durationText = durationInput.Value.Trim();
                if (!Fmt.TryDuration(durationText, out duration))
                {
                    ShowFieldError("Длительность — число секунд от 0. 0 или пусто — весь клип.",
                        durationInput);
                    return;
                }

                if (info.Duration > 0 && start >= info.Duration - 0.05)
                {
                    ShowFieldError("Начало совпадает с концом видео.", startInput);
                    return;
                }

                double available = info.Duration > 0 ? Math.Max(0, info.Duration - start) : -1;
                effective = duration > 0
                    ? (available > 0 ? Math.Min(duration, available) : duration)
                    : (available > 0 ? available : 0);
                if (effective > 0 && effective < 0.1)
                {
                    MessageBox.Show(this, "Слишком короткий фрагмент — выберите другую длительность.",
                        Program.AppName, MessageBoxButtons.OK, MessageBoxIcon.Information);
                    return;
                }
            }

            double widthValue;
            string widthText = widthInput.Value.Trim();
            if (widthText.Length == 0) widthValue = 0;
            else if (!Fmt.TryNum(widthText, out widthValue) || widthValue < 0 || widthValue > 1920)
            {
                ShowFieldError("Ширина должна быть от 0 до 1920 пикселей.", widthInput);
                return;
            }

            double fpsValue = 30;
            if (!imageInput)
            {
                if (!Fmt.TryNum(fpsInput.Value.Trim(), out fpsValue) || fpsValue < 1 || fpsValue > 60)
                {
                    ShowFieldError("Кадров в секунду — от 1 до 60.", fpsInput);
                    return;
                }
            }

            double limitMb = 0;
            string limitText = limitInput.Value.Trim();
            if (limitText.Length > 0 &&
                (!Fmt.TryNum(limitText, out limitMb) || limitMb < 0 || limitMb > 1000))
            {
                ShowFieldError("Лимит размера — от 0 до 1000 МБ. Пусто или 0 — без лимита.",
                    limitInput);
                return;
            }
            long limitBytes = limitMb > 0 ? (long)Math.Round(limitMb * 1024.0 * 1024.0) : 0;

            tempRoot = Path.Combine(Path.GetTempPath(),
                "flamingif-" + Guid.NewGuid().ToString("N").Substring(0, 8));
            try
            {
                Directory.CreateDirectory(tempRoot);
                tempDirs.Add(tempRoot);
            }
            catch (Exception ex)
            {
                MessageBox.Show(this, "Не удалось создать временную папку.\n\n" + ex.Message,
                    Program.AppName, MessageBoxButtons.OK, MessageBoxIcon.Error);
                return;
            }

            ConversionOptions options = new ConversionOptions();
            options.Input = sourcePath;
            options.Output = Path.Combine(tempRoot, "result.gif");
            options.Palette = Path.Combine(tempRoot, "palette.png");
            options.TempDir = tempRoot;
            options.Start = imageInput ? 0 : start;
            options.Duration = imageInput ? 0 : (duration > 0 ? effective : 0);
            options.Width = (int)Math.Round(widthValue);
            options.Fps = (int)Math.Round(fpsValue);
            options.Colors = 256;
            options.Dither = DitherName(ditherIndex);
            options.Loop = loopToggle.Checked;
            options.Fast = fastToggle.Checked;
            options.Info = info;

            busy = true;
            converter = new Converter();
            UpdateActions();
            string detail;
            if (imageInput)
            {
                int shownWidth = options.Width > 0 && info.Width > 0
                    ? Math.Min(options.Width, info.Width)
                    : (info.Width > 0 ? info.Width : options.Width);
                detail = "картинка · " + (shownWidth > 0 ? shownWidth + " px" : "оригинал");
            }
            else
            {
                detail = (effective > 0 ? Fmt.Time(effective) : "весь клип") + " · " +
                    options.Fps + " fps · " +
                    (options.Width > 0 ? options.Width.ToString() + " px" : "оригинал");
            }
            ShowProgress("Готовимся…", detail);

            Task.Factory.StartNew(delegate
            {
                try
                {
                    converter.Run(options, ReportProgress);
                    if (limitBytes > 0) CompressToLimit(options, converter, limitBytes);
                    try
                    {
                        BeginInvoke((MethodInvoker)delegate { FinishSuccess(options.Output); });
                    }
                    catch { }
                }
                catch (ConversionCancelledException)
                {
                    try
                    {
                        BeginInvoke((MethodInvoker)delegate { FinishFailure("Конвертация отменена.", false); });
                    }
                    catch { }
                }
                catch (Exception ex)
                {
                    string message = ex.Message;
                    try
                    {
                        BeginInvoke((MethodInvoker)delegate { FinishFailure(message, true); });
                    }
                    catch { }
                }
            });
        }

        /// <summary>Перекодирует GIF, пока он не влезет в заданный лимит.</summary>
        private void CompressToLimit(ConversionOptions options, Converter converter, long limitBytes)
        {
            for (int attempt = 0; attempt < 4; attempt++)
            {
                FileInfo file;
                try { file = new FileInfo(options.Output); }
                catch { return; }
                if (!file.Exists || file.Length <= limitBytes) return;

                double ratio = (double)limitBytes / Math.Max(1, file.Length);
                double scale = Math.Sqrt(ratio) * 0.92;
                if (scale > 0.90) scale = 0.90;
                if (scale < 0.40) scale = 0.40;

                int currentWidth = options.Width > 0
                    ? options.Width
                    : (info != null && info.Width > 0 ? info.Width : 480);
                int nextWidth = (int)Math.Round(currentWidth * scale);
                if (nextWidth >= currentWidth) nextWidth = Math.Max(80, currentWidth - 40);
                if (nextWidth < 80) nextWidth = 80;
                options.Width = nextWidth;
                if (options.Fps > 10)
                    options.Fps = Math.Max(10, (int)Math.Round(options.Fps * 0.85));
                if (options.Colors > 128) options.Colors = 128;

                ReportProgress(0, "Сжимаем под лимит…");
                converter.Run(options, ReportProgress);
            }
        }

        private void ReportProgress(int percent, string stage)
        {
            int now = Environment.TickCount;
            if (percent < 100 && now - lastReportTick < 110) return;
            if (percent < 100) lastReportTick = now;

            try
            {
                BeginInvoke((MethodInvoker)delegate
                {
                    if (!busy) return;
                    progressBar.Value = percent;
                    percentLabel.Text = percent + "%";
                    stageLabel.Text = stage;
                });
            }
            catch { }
        }

        private void ShowProgress(string stage, string sub)
        {
            lastReportTick = 0;
            progressBar.Value = 0;
            percentLabel.Text = "0%";
            stageLabel.Text = stage;
            progressSub.Text = sub;
            emptyState.Visible = false;
            resultView.Visible = false;
            progressView.Visible = true;
            cancelButton.Enabled = true;
            if (copyButton != null) copyButton.Text = "Копировать";
        }

        private void FinishSuccess(string output)
        {
            busy = false;
            converter = null;
            UpdateActions();

            Image image;
            try
            {
                preview.Image = null;
                if (previewStream != null) previewStream.Dispose();
                previewStream = new MemoryStream(File.ReadAllBytes(output));
                image = Image.FromStream(previewStream);
            }
            catch (Exception ex)
            {
                FinishFailure("Не удалось открыть готовый GIF: " + ex.Message, true);
                return;
            }

            preview.Image = image;
            resultPath = output;
            resultMeta.Text = Fmt.Size(new FileInfo(output).Length) + "   ·   " +
                image.Width + "×" + image.Height;
            progressView.Visible = false;
            emptyState.Visible = false;
            resultView.Visible = true;
            saveButton.Text = "Сохранить";
            if (copyButton != null) copyButton.Text = "Копировать";
        }

        private void FinishFailure(string message, bool showDialog)
        {
            busy = false;
            converter = null;
            UpdateActions();
            progressView.Visible = false;
            bool hasResult = resultPath != null && File.Exists(resultPath);
            resultView.Visible = hasResult;
            emptyState.Visible = !hasResult;
            DropCurrentTemp();

            if (showDialog)
            {
                MessageBox.Show(this, message, Program.AppName,
                    MessageBoxButtons.OK, MessageBoxIcon.Warning);
            }
        }

        private void CancelConversion()
        {
            if (!busy || converter == null) return;
            cancelButton.Enabled = false;
            stageLabel.Text = "Останавливаем…";
            progressSub.Text = "";
            converter.Cancel();
        }

        private void ShowFieldError(string message, Control field)
        {
            MessageBox.Show(this, message, Program.AppName,
                MessageBoxButtons.OK, MessageBoxIcon.Information);
            if (field != null) field.Focus();
        }

        private static string DitherName(int index)
        {
            if (index == 1) return "sierra2_4a";
            if (index == 2) return "none";
            return "bayer";
        }

        private void SetDither(int index)
        {
            ditherIndex = index;
            ditherBayer.Active = index == 0;
            ditherSierra.Active = index == 1;
            ditherNone.Active = index == 2;
            ditherBayer.Invalidate();
            ditherSierra.Invalidate();
            ditherNone.Invalidate();
        }

        /* ---------------------------------------------------------- Результат */

        private void SaveResult()
        {
            if (resultPath == null || !File.Exists(resultPath)) return;
            using (SaveFileDialog dialog = new SaveFileDialog())
            {
                dialog.Title = "Сохранить GIF";
                dialog.Filter = "GIF-файл|*.gif";
                dialog.DefaultExt = "gif";
                dialog.AddExtension = true;
                dialog.FileName = SafeName(sourcePath) + ".gif";
                try
                {
                    string dir = SavePaths.Desktop();
                    if (!string.IsNullOrEmpty(dir) && Directory.Exists(dir)) dialog.InitialDirectory = dir;
                }
                catch { }

                if (dialog.ShowDialog(this) != DialogResult.OK) return;
                try
                {
                    File.Copy(resultPath, dialog.FileName, true);
                    saveButton.Text = "Сохранено";
                }
                catch (Exception ex)
                {
                    MessageBox.Show(this, "Не удалось сохранить файл.\n\n" + ex.Message,
                        Program.AppName, MessageBoxButtons.OK, MessageBoxIcon.Error);
                }
            }
        }

        private static string SafeName(string path)
        {
            if (string.IsNullOrEmpty(path)) return "video";
            string name = Path.GetFileNameWithoutExtension(path);
            return string.IsNullOrEmpty(name) ? "video" : name;
        }

        private void OpenResult()
        {
            if (resultPath == null || !File.Exists(resultPath)) return;
            try
            {
                Process.Start(resultPath);
            }
            catch (Exception ex)
            {
                MessageBox.Show(this, "Не удалось открыть файл.\n\n" + ex.Message,
                    Program.AppName, MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }

        /* ------------------------------------------------------- Перетаскивание */

        private void EnableDrop(Control root)
        {
            root.AllowDrop = true;
            root.DragEnter += OnDragEnter;
            root.DragOver += OnDragOver;
            root.DragLeave += OnDragLeave;
            root.DragDrop += OnDragDrop;

            foreach (Control child in root.Controls)
            {
                if (child is TextBoxBase || child is ComboBox) continue;
                EnableDrop(child);
            }
        }

        private static string FirstFile(IDataObject data)
        {
            if (data == null || !data.GetDataPresent(DataFormats.FileDrop)) return null;
            string[] files = data.GetData(DataFormats.FileDrop) as string[];
            if (files == null || files.Length == 0) return null;
            return files[0];
        }

        private void OnDragEnter(object sender, DragEventArgs e)
        {
            string file = busy ? null : FirstFile(e.Data);
            if (file != null)
            {
                e.Effect = DragDropEffects.Copy;
                drop.Highlight = true;
                drop.Invalidate();
            }
            else
            {
                e.Effect = DragDropEffects.None;
            }
        }

        private void OnDragOver(object sender, DragEventArgs e)
        {
            e.Effect = !busy && FirstFile(e.Data) != null
                ? DragDropEffects.Copy
                : DragDropEffects.None;
        }

        private void OnDragLeave(object sender, EventArgs e)
        {
            drop.Highlight = false;
            drop.Invalidate();
        }

        private void OnDragDrop(object sender, DragEventArgs e)
        {
            drop.Highlight = false;
            drop.Invalidate();
            if (busy) return;
            string file = FirstFile(e.Data);
            if (file != null) LoadVideo(file);
        }

        /* ------------------------------------------------------------- Фон */

        private void SetupBackground()
        {
            BackgroundSettings.Changed += ApplyBackground;
            ApplyBackground();
        }

        private void ApplyBackground()
        {
            string path = BackgroundSettings.ImagePath;
            Color color = BackgroundSettings.FillColor.HasValue
                ? BackgroundSettings.FillColor.Value
                : Color.Empty;
            bool changed = !string.Equals(path, appliedBackgroundPath,
                    StringComparison.OrdinalIgnoreCase) ||
                color.ToArgb() != appliedBackgroundColor.ToArgb();
            if (changed)
            {
                appliedBackgroundPath = path;
                appliedBackgroundColor = color;
                StopBackground();
            }
            if (!string.IsNullOrEmpty(path) && File.Exists(path) &&
                (changed || backgroundImage == null))
            {
                try
                {
                    backgroundStream = new MemoryStream(File.ReadAllBytes(path));
                    backgroundImage = Image.FromStream(backgroundStream);
                    // Фон всегда статичный: GIF заранее превращается в PNG.
                    backgroundAnimated = false;
                    backgroundFrameHandler = null;
                }
                catch
                {
                    StopBackground();
                }
            }
            Invalidate(true);
        }

        private void OnBackgroundFrame(object sender, EventArgs e)
        {
            if (IsDisposed || !IsHandleCreated || movingWindow) return;
            int now = Environment.TickCount;
            if (unchecked(now - lastBackgroundFrameTick) < 70) return;
            lastBackgroundFrameTick = now;
            try
            {
                System.Threading.Interlocked.Increment(ref backgroundFrameVersion);
                BeginInvoke((MethodInvoker)delegate { Invalidate(); });
            }
            catch
            {
            }
        }

        private void StopBackground()
        {
            DisposeBackgroundFrameCache();
            if (backgroundImage != null)
            {
                if (backgroundAnimated && backgroundFrameHandler != null)
                {
                    try { ImageAnimator.StopAnimate(backgroundImage, backgroundFrameHandler); } catch { }
                }
                backgroundImage.Dispose();
                backgroundImage = null;
            }
            backgroundAnimated = false;
            backgroundFrameHandler = null;
            if (backgroundStream != null)
            {
                backgroundStream.Dispose();
                backgroundStream = null;
            }
        }

        /* ------------------------------------------------------------- Очистка */

        private void Shutdown()
        {
            BackgroundSettings.Changed -= ApplyBackground;
            StopBackground();
            if (shimmerTimer != null)
            {
                shimmerTimer.Stop();
                shimmerTimer.Dispose();
                shimmerTimer = null;
            }
            if (themeTimer != null)
            {
                themeTimer.Stop();
                themeTimer.Dispose();
                themeTimer = null;
            }
            if (converter != null) converter.Cancel();
            if (preview != null)
            {
                preview.Image = null;
            }
            if (previewStream != null)
            {
                previewStream.Dispose();
                previewStream = null;
            }
            CleanupTemp();
        }

        private void CleanupTemp()
        {
            for (int i = 0; i < tempDirs.Count; i++)
            {
                try
                {
                    if (Directory.Exists(tempDirs[i])) Directory.Delete(tempDirs[i], true);
                }
                catch { }
            }
            tempDirs.Clear();
            tempRoot = null;
        }

        private void DropCurrentTemp()
        {
            string dir = tempRoot;
            tempRoot = null;
            if (string.IsNullOrEmpty(dir)) return;
            tempDirs.Remove(dir);
            try
            {
                if (Directory.Exists(dir)) Directory.Delete(dir, true);
            }
            catch { }
        }
    }
}
