using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Windows.Forms;

namespace FlaminGif
{
    internal sealed partial class MainForm
    {
        private DropCard drop;
        private FlatInput startInput;
        private FlatInput durationInput;
        private Label startLabel;
        private Label durationLabel;
        private Label widthLabel;
        private Label fpsLabel;
        private Label imageNote;
        private FlatInput widthInput;
        private FlatInput fpsInput;
        private FlatInput limitInput;
        private Label limitLabel;
        private PillButton ditherBayer;
        private PillButton ditherSierra;
        private PillButton ditherNone;
        private int ditherIndex;
        private ToggleRow loopToggle;
        private ToggleRow fastToggle;
        private PillButton convertButton;
        private PillButton cancelButton;
        private IconButton downloadsButton;
        private IconButton settingsButton;
        private IconButton gameButton;
        private IconButton editorButton;
        private IconButton gifToolsButton;
        private IconButton discordButton;
        private IconButton donateButton;
        private IconButton bellButton;
        private InfoBadge infoBadge;
        private ToolTip headerTip;

        private Panel progressView;
        private Label percentLabel;
        private Label stageLabel;
        private SlimBar progressBar;
        private Label progressSub;

        private Panel resultView;
        private Panel previewHost;
        private PictureBox preview;
        private Label resultMeta;
        private PillButton saveButton;
        private PillButton copyButton;
        private PillButton openButton;

        private EmptyState emptyState;
        private Card settingsCard;
        private Card resultCard;
        private Panel sidebar;
        private Label pageTitle;
        private Label pageSubtitle;
        private Label settingsSubtitle;

        private static Label Lbl(string text, Font font, Color color, int x, int y, int w, int h,
            ContentAlignment align)
        {
            Label label = new Label();
            label.Text = text;
            label.Font = font;
            label.ForeColor = color;
            label.BackColor = Color.Transparent;
            label.AutoSize = false;
            label.UseMnemonic = false;
            label.TextAlign = align;
            label.Tag = Ui.RoleOf(color);
            label.SetBounds(Ui.P(x), Ui.P(y), Ui.P(w), Ui.P(h));
            return label;
        }

        private static Label Lbl(string text, Font font, Color color, int x, int y, int w, int h)
        {
            return Lbl(text, font, color, x, y, w, h, ContentAlignment.MiddleLeft);
        }

        private void BuildUi()
        {
            SuspendLayout();

            Text = Program.AppName + " " + Program.Version;
            BackColor = Ui.Bg;
            Font = Ui.Base;
            AutoScaleMode = AutoScaleMode.None;
            ClientSize = new Size(Ui.P(1060), Ui.P(634));
            FormBorderStyle = FormBorderStyle.FixedSingle;
            SizeGripStyle = SizeGripStyle.Hide;
            MaximizeBox = false;
            StartPosition = FormStartPosition.CenterScreen;
            DoubleBuffered = true;
            try
            {
                Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
            }
            catch { }

            // Keep every tool action in one compact icon rail.
            sidebar = new Panel();
            sidebar.BackColor = Ui.Card;
            sidebar.Tag = "surface";
            sidebar.SetBounds(0, 0, Ui.P(68), ClientSize.Height);
            sidebar.Anchor = AnchorStyles.Top | AnchorStyles.Bottom | AnchorStyles.Left;
            sidebar.Paint += delegate(object s, PaintEventArgs e)
            {
                using (Pen pen = new Pen(Ui.Border))
                    e.Graphics.DrawLine(pen, sidebar.Width - 1, 0, sidebar.Width - 1, sidebar.Height);
            };
            Controls.Add(sidebar);

            LogoBadge logo = new LogoBadge();
            logo.SetBounds(Ui.P(15), Ui.P(16), Ui.P(38), Ui.P(38));
            sidebar.Controls.Add(logo);
            gameButton = new IconButton(IconKind.Gamepad);
            gameButton.SetBounds(Ui.P(14), Ui.P(72), Ui.P(40), Ui.P(40));
            gameButton.Click += delegate { OpenGame(); };
            sidebar.Controls.Add(gameButton);

            editorButton = new IconButton(IconKind.Editor);
            editorButton.SetBounds(Ui.P(14), Ui.P(120), Ui.P(40), Ui.P(40));
            editorButton.Click += delegate { OpenEditor(); };
            sidebar.Controls.Add(editorButton);

            gifToolsButton = new IconButton(IconKind.Frames);
            gifToolsButton.SetBounds(Ui.P(14), Ui.P(168), Ui.P(40), Ui.P(40));
            gifToolsButton.Click += delegate { OpenGifTools(); };
            sidebar.Controls.Add(gifToolsButton);

            downloadsButton = new IconButton(IconKind.Download);
            downloadsButton.SetBounds(Ui.P(14), Ui.P(216), Ui.P(40), Ui.P(40));
            downloadsButton.Click += delegate { OpenMediaDownload(false); };
            sidebar.Controls.Add(downloadsButton);

            IconButton convertButtonRail = new IconButton(IconKind.Convert);
            convertButtonRail.SetBounds(Ui.P(14), Ui.P(264), Ui.P(40), Ui.P(40));
            convertButtonRail.Active = true;
            sidebar.Controls.Add(convertButtonRail);

            discordButton = new IconButton(IconKind.Discord);
            discordButton.SetBounds(Ui.P(14), ClientSize.Height - Ui.P(230), Ui.P(40), Ui.P(40));
            discordButton.Anchor = AnchorStyles.Left | AnchorStyles.Bottom;
            discordButton.Click += delegate { OpenLink("https://discord.gg/yMaS9HbjHV"); };
            sidebar.Controls.Add(discordButton);
            donateButton = new IconButton(IconKind.Donate);
            donateButton.SetBounds(Ui.P(14), ClientSize.Height - Ui.P(182), Ui.P(40), Ui.P(40));
            donateButton.Anchor = AnchorStyles.Left | AnchorStyles.Bottom;
            donateButton.Click += delegate { OpenLink("https://www.donationalerts.com/r/arsikfox16"); };
            sidebar.Controls.Add(donateButton);

            settingsButton = new IconButton(IconKind.Settings);
            settingsButton.SetBounds(Ui.P(14), ClientSize.Height - Ui.P(134), Ui.P(40), Ui.P(40));
            settingsButton.Anchor = AnchorStyles.Left | AnchorStyles.Bottom;
            settingsButton.Click += delegate { OpenSettings(); };
            sidebar.Controls.Add(settingsButton);

            bellButton = new IconButton(IconKind.Bell);
            bellButton.SetBounds(Ui.P(14), ClientSize.Height - Ui.P(86), Ui.P(40), Ui.P(40));
            bellButton.Anchor = AnchorStyles.Left | AnchorStyles.Bottom;
            bellButton.Click += delegate { ShowAnnouncements(); };
            sidebar.Controls.Add(bellButton);

            infoBadge = new InfoBadge();
            infoBadge.InfoText = "Coder: deepseek v4.1 flash, arsikfox14\n" +
                "Alpha-tester: dismasdismavich\nBeta-tester: ?\nDonaters: ?";
            infoBadge.SetBounds(Ui.P(23), ClientSize.Height - Ui.P(32), Ui.P(22), Ui.P(22));
            infoBadge.Anchor = AnchorStyles.Left | AnchorStyles.Bottom;
            infoBadge.Click += delegate { ShowCredits(); };
            sidebar.Controls.Add(infoBadge);

            pageTitle = Lbl(Loc.T("FlaminGif"), Ui.H1, Ui.Text, 94, 14, 440, 32);
            Controls.Add(pageTitle);
            pageSubtitle = Lbl(Loc.T("Создать GIF · локальная конвертация видео и изображений"), Ui.Small, Ui.Muted, 96, 46, 560, 20);
            Controls.Add(pageSubtitle);

            headerTip = new ToolTip();
            headerTip.SetToolTip(gameButton, Loc.T("Игры · Змейка, Сапёр, Блок Бласт"));
            headerTip.SetToolTip(editorButton, Loc.T("Видеоредактор · обрезка видео и фото"));
            headerTip.SetToolTip(gifToolsButton, Loc.T("GIF-инструменты · кадры и сборка"));
            headerTip.SetToolTip(downloadsButton, Loc.T("Скачать видео, музыку или TikTok"));
            headerTip.SetToolTip(settingsButton, Loc.T("Настройки · тема оформления"));
            headerTip.SetToolTip(bellButton, Loc.T("Объявления"));
            headerTip.SetToolTip(discordButton, Loc.T("Discord — чат сообщества"));
            headerTip.SetToolTip(donateButton, Loc.T("Поддержать проект · Donate"));

            headerTip.AutoPopDelay = 15000;
            headerTip.InitialDelay = 250;
            headerTip.ReshowDelay = 100;
            headerTip.ShowAlways = true;
            headerTip.SetToolTip(infoBadge, infoBadge.InfoText);

            drop = new DropCard();
            drop.SetBounds(Ui.P(94), Ui.P(82), ClientSize.Width - Ui.P(112), Ui.P(96));
            drop.Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right;
            drop.PickFile += delegate { PickFile(); };
            ContextMenuStrip dropMenu = new ContextMenuStrip();
            dropMenu.ShowImageMargin = false;
            dropMenu.ShowCheckMargin = false;
            dropMenu.Font = Ui.Base;
            dropMenu.BackColor = Ui.Card;
            dropMenu.ForeColor = Ui.Text;
            dropMenu.Renderer = new MenuRenderer();
            AddMenuItem(dropMenu, "Вставить из буфера", delegate { PasteFromClipboard(); });
            AddMenuItem(dropMenu, "Выбрать файл…", delegate { PickFile(); });
            drop.ContextMenuStrip = dropMenu;
            Controls.Add(drop);

            settingsCard = new Card();
            settingsCard.SetBounds(Ui.P(94), Ui.P(196), Ui.P(570), ClientSize.Height - Ui.P(214));
            settingsCard.Anchor = AnchorStyles.Top | AnchorStyles.Bottom | AnchorStyles.Left;
            Controls.Add(settingsCard);

            settingsCard.Controls.Add(Lbl(Loc.T("Параметры конвертации"), Ui.H2, Ui.Text, 20, 18, 360, 28));
            settingsSubtitle = Lbl(Loc.T("Настройте фрагмент, размер и качество"), Ui.Tiny, Ui.Faint, 22, 46, 420, 18);
            settingsCard.Controls.Add(settingsSubtitle);

            startLabel = Lbl(Loc.T("НАЧАЛО · СЕК"), Ui.Tiny, Ui.Muted, 20, 68, 220, 16);
            settingsCard.Controls.Add(startLabel);
            durationLabel = Lbl(Loc.T("ДЛИТЕЛЬНОСТЬ · СЕК"), Ui.Tiny, Ui.Muted, 270, 68, 240, 16);
            settingsCard.Controls.Add(durationLabel);
            widthLabel = Lbl(Loc.T("ШИРИНА · PX"), Ui.Tiny, Ui.Muted, 20, 128, 150, 16);
            settingsCard.Controls.Add(widthLabel);
            fpsLabel = Lbl(Loc.T("КАДРЫ В СЕКУНДУ"), Ui.Tiny, Ui.Muted, 190, 128, 160, 16);
            settingsCard.Controls.Add(fpsLabel);
            limitLabel = Lbl(Loc.T("ЛИМИТ · МБ"), Ui.Tiny, Ui.Muted, 370, 128, 140, 16);
            settingsCard.Controls.Add(limitLabel);

            imageNote = Lbl(Loc.T("Для изображения временной отрезок и частота кадров не применяются."),
                Ui.Small, Ui.Muted, 20, 68, 500, 42);
            imageNote.Visible = false;
            settingsCard.Controls.Add(imageNote);

            startInput = new FlatInput();
            startInput.SetBounds(Ui.P(20), Ui.P(86), Ui.P(230), Ui.P(34));
            startInput.Value = "0";
            settingsCard.Controls.Add(startInput);

            durationInput = new FlatInput();
            durationInput.SetBounds(Ui.P(270), Ui.P(86), Ui.P(240), Ui.P(34));
            durationInput.Placeholder = "весь клип";
            settingsCard.Controls.Add(durationInput);

            widthInput = new FlatInput();
            widthInput.SetBounds(Ui.P(20), Ui.P(146), Ui.P(150), Ui.P(34));
            widthInput.Value = "480";
            settingsCard.Controls.Add(widthInput);

            fpsInput = new FlatInput();
            fpsInput.SetBounds(Ui.P(190), Ui.P(146), Ui.P(160), Ui.P(34));
            fpsInput.Value = "30";
            settingsCard.Controls.Add(fpsInput);
            headerTip.SetToolTip(widthInput, Loc.T("0 — оригинальная ширина"));
            headerTip.SetToolTip(fpsInput, Loc.T("От 1 до 60 кадров в секунду"));

            limitInput = new FlatInput();
            limitInput.SetBounds(Ui.P(370), Ui.P(146), Ui.P(140), Ui.P(34));
            limitInput.Placeholder = "без лимита";
            settingsCard.Controls.Add(limitInput);

            settingsCard.Controls.Add(Lbl(Loc.T("ПАЛИТРА И СГЛАЖИВАНИЕ"), Ui.Tiny, Ui.Muted, 20, 194, 300, 16));

            ditherBayer = new PillButton();
            ditherBayer.Text = "Байер — компактнее";
            ditherBayer.Font = Ui.Small;
            ditherBayer.SetBounds(Ui.P(20), Ui.P(214), Ui.P(155), Ui.P(34));
            settingsCard.Controls.Add(ditherBayer);

            ditherSierra = new PillButton();
            ditherSierra.Text = "Sierra — плавнее";
            ditherSierra.Font = Ui.Small;
            ditherSierra.SetBounds(Ui.P(185), Ui.P(214), Ui.P(155), Ui.P(34));
            settingsCard.Controls.Add(ditherSierra);

            ditherNone = new PillButton();
            ditherNone.Text = "Без сглаживания";
            ditherNone.Font = Ui.Small;
            ditherNone.SetBounds(Ui.P(350), Ui.P(214), Ui.P(160), Ui.P(34));
            settingsCard.Controls.Add(ditherNone);

            ditherBayer.Click += delegate { SetDither(0); };
            ditherSierra.Click += delegate { SetDither(1); };
            ditherNone.Click += delegate { SetDither(2); };
            SetDither(1);

            loopToggle = new ToggleRow();
            loopToggle.SetBounds(Ui.P(20), Ui.P(264), Ui.P(520), Ui.P(38));
            loopToggle.Title = "Бесконечный цикл";
            loopToggle.Subtitle = "GIF будет повторяться без остановки";
            loopToggle.Checked = true;
            settingsCard.Controls.Add(loopToggle);

            fastToggle = new ToggleRow();
            fastToggle.SetBounds(Ui.P(20), Ui.P(310), Ui.P(520), Ui.P(38));
            fastToggle.Title = "Быстрый режим";
            fastToggle.Subtitle = "Один проход вместо двух: быстрее, но палитра чуть беднее";
            settingsCard.Controls.Add(fastToggle);

            convertButton = new PillButton();
            convertButton.Accent = true;
            convertButton.Text = "Сделать GIF";
            convertButton.Font = Ui.Bold;
            convertButton.SetBounds(Ui.P(20), Ui.P(370), Ui.P(250), Ui.P(42));
            convertButton.Click += delegate { StartConversion(); };
            settingsCard.Controls.Add(convertButton);

            cancelButton = new PillButton();
            cancelButton.Ghost = true;
            cancelButton.Text = "Отменить";
            cancelButton.SetBounds(Ui.P(280), Ui.P(370), Ui.P(250), Ui.P(42));
            cancelButton.Visible = false;
            cancelButton.Click += delegate { CancelConversion(); };
            settingsCard.Controls.Add(cancelButton);

            resultCard = new Card();
            resultCard.SetBounds(Ui.P(700), Ui.P(196), ClientSize.Width - Ui.P(724), ClientSize.Height - Ui.P(214));
            resultCard.Anchor = AnchorStyles.Top | AnchorStyles.Bottom | AnchorStyles.Left | AnchorStyles.Right;
            Controls.Add(resultCard);

            resultCard.Controls.Add(Lbl(Loc.T("Предпросмотр"), Ui.H2, Ui.Text, 20, 18, 300, 28));
            resultCard.Controls.Add(Lbl(Loc.T("Результат конвертации"), Ui.Tiny, Ui.Faint, 22, 46, 300, 18));

            emptyState = new EmptyState();
            emptyState.SetBounds(Ui.P(0), Ui.P(68), resultCard.Width, resultCard.Height - Ui.P(68));
            emptyState.Anchor = AnchorStyles.Top | AnchorStyles.Bottom | AnchorStyles.Left | AnchorStyles.Right;
            resultCard.Controls.Add(emptyState);

            progressView = new Panel();
            progressView.BackColor = Color.Transparent;
            progressView.SetBounds(Ui.P(0), Ui.P(68), resultCard.Width, resultCard.Height - Ui.P(68));
            progressView.Anchor = AnchorStyles.Top | AnchorStyles.Bottom | AnchorStyles.Left | AnchorStyles.Right;
            progressView.Visible = false;
            resultCard.Controls.Add(progressView);

            percentLabel = Lbl("0%", new Font("Segoe UI", 36f, FontStyle.Bold), Ui.Accent,
                18, 120, 300, 68, ContentAlignment.MiddleCenter);
            progressView.Controls.Add(percentLabel);

            stageLabel = Lbl("Готовимся…", Ui.Base, Ui.Muted, 18, 194, 300, 26,
                ContentAlignment.MiddleCenter);
            progressView.Controls.Add(stageLabel);

            progressBar = new SlimBar();
            progressBar.SetBounds(Ui.P(24), Ui.P(238), Ui.P(300), Ui.P(10));
            progressView.Controls.Add(progressBar);

            progressSub = Lbl("", Ui.Tiny, Ui.Faint, 18, 258, 300, 24,
                ContentAlignment.MiddleCenter);
            progressView.Controls.Add(progressSub);

            resultView = new Panel();
            resultView.BackColor = Color.Transparent;
            resultView.SetBounds(Ui.P(0), Ui.P(68), resultCard.Width, resultCard.Height - Ui.P(68));
            resultView.Anchor = AnchorStyles.Top | AnchorStyles.Bottom | AnchorStyles.Left | AnchorStyles.Right;
            resultView.Visible = false;
            resultCard.Controls.Add(resultView);

            previewHost = new Panel();
            previewHost.SetBounds(Ui.P(20), Ui.P(12), resultCard.Width - Ui.P(40), Ui.P(290));
            previewHost.Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right;
            previewHost.BackColor = Ui.Card;
            previewHost.Tag = "surface";
            previewHost.Paint += delegate(object s, PaintEventArgs e)
            {
                e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
                Rectangle r = new Rectangle(0, 0, previewHost.Width - 1, previewHost.Height - 1);
                Ui.StrokeRound(e.Graphics, r, Ui.P(10), Ui.Border, 1f);
            };
            resultView.Controls.Add(previewHost);

            preview = new PictureBox();
            preview.SetBounds(Ui.P(6), Ui.P(6), previewHost.Width - Ui.P(12), previewHost.Height - Ui.P(12));
            preview.Anchor = AnchorStyles.Top | AnchorStyles.Bottom | AnchorStyles.Left | AnchorStyles.Right;
            preview.SizeMode = PictureBoxSizeMode.Zoom;
            preview.BackColor = Ui.Card;
            preview.Tag = "surface";
            previewHost.Controls.Add(preview);

            resultMeta = Lbl("", Ui.Small, Ui.Muted, 18, 312, resultCard.Width - Ui.P(36), Ui.P(24),
                ContentAlignment.MiddleCenter);
            resultMeta.Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right;
            resultView.Controls.Add(resultMeta);

            saveButton = new PillButton();
            saveButton.Accent = true;
            saveButton.Text = "Сохранить";
            saveButton.Font = Ui.Bold;
            saveButton.SetBounds(Ui.P(20), Ui.P(354), Ui.P(112), Ui.P(44));
            saveButton.Anchor = AnchorStyles.Top | AnchorStyles.Left;
            saveButton.Click += delegate { SaveResult(); };
            resultView.Controls.Add(saveButton);

            copyButton = new PillButton();
            copyButton.Ghost = true;
            copyButton.Text = "Копировать";
            copyButton.SetBounds(Ui.P(140), Ui.P(354), Ui.P(112), Ui.P(44));
            copyButton.Anchor = AnchorStyles.Top | AnchorStyles.Left;
            copyButton.Click += delegate { CopyResult(); };
            resultView.Controls.Add(copyButton);

            openButton = new PillButton();
            openButton.Ghost = true;
            openButton.Text = "Открыть";
            openButton.SetBounds(Ui.P(260), Ui.P(354), Ui.P(112), Ui.P(44));
            openButton.Anchor = AnchorStyles.Top | AnchorStyles.Left;
            openButton.Click += delegate { OpenResult(); };
            resultView.Controls.Add(openButton);

            headerTip.SetToolTip(infoBadge, infoBadge.InfoText);
            Resize += delegate { LayoutDashboard(); };
            LayoutDashboard();
            ResumeLayout(false);
        }

        private void LayoutDashboard()
        {
            if (settingsCard == null || resultCard == null || drop == null) return;
            int x = Ui.P(94);
            int gap = Ui.P(18);
            int right = Ui.P(18);
            int width = Math.Max(Ui.P(300), ClientSize.Width - x - right);
            int settingsWidth = (width - gap) * 3 / 5;
            int resultWidth = width - gap - settingsWidth;
            int top = Ui.P(196);
            int height = Math.Max(Ui.P(416), ClientSize.Height - Ui.P(214));
            settingsCard.SetBounds(x, top, settingsWidth, height);
            resultCard.SetBounds(x + settingsWidth + gap, top, resultWidth, height);
            drop.SetBounds(x, Ui.P(82), width, Ui.P(96));
            int third = Math.Max(Ui.P(115), (settingsWidth - Ui.P(60)) / 3);
            widthLabel.SetBounds(Ui.P(20), Ui.P(128), third, Ui.P(16));
            widthInput.SetBounds(Ui.P(20), Ui.P(146), third, Ui.P(34));
            fpsLabel.SetBounds(Ui.P(30) + third, Ui.P(128), third, Ui.P(16));
            fpsInput.SetBounds(Ui.P(30) + third, Ui.P(146), third, Ui.P(34));
            limitLabel.SetBounds(Ui.P(40) + third * 2, Ui.P(128), third, Ui.P(16));
            limitInput.SetBounds(Ui.P(40) + third * 2, Ui.P(146), third, Ui.P(34));
            int choice = Math.Max(Ui.P(120), (settingsWidth - Ui.P(60)) / 3);
            ditherBayer.SetBounds(Ui.P(20), Ui.P(214), choice, Ui.P(34));
            ditherSierra.SetBounds(Ui.P(30) + choice, Ui.P(214), choice, Ui.P(34));
            ditherNone.SetBounds(Ui.P(40) + choice * 2, Ui.P(214), choice, Ui.P(34));
            loopToggle.SetBounds(Ui.P(20), Ui.P(264), settingsWidth - Ui.P(40), Ui.P(38));
            fastToggle.SetBounds(Ui.P(20), Ui.P(310), settingsWidth - Ui.P(40), Ui.P(38));
            int half = (settingsWidth - Ui.P(60)) / 2;
            int convertActionY = Math.Max(Ui.P(360), height - Ui.P(54));
            convertButton.SetBounds(Ui.P(20), convertActionY, half, Ui.P(42));
            cancelButton.SetBounds(Ui.P(40) + half, convertActionY, half, Ui.P(42));
            emptyState.SetBounds(0, Ui.P(68), resultWidth, height - Ui.P(68));
            progressView.SetBounds(0, Ui.P(68), resultWidth, height - Ui.P(68));
            resultView.SetBounds(0, Ui.P(68), resultWidth, height - Ui.P(68));
            previewHost.SetBounds(Ui.P(20), Ui.P(12), Math.Max(Ui.P(180), resultWidth - Ui.P(40)), Math.Max(Ui.P(180), height - Ui.P(190)));
            preview.SetBounds(Ui.P(6), Ui.P(6), previewHost.Width - Ui.P(12), previewHost.Height - Ui.P(12));
            resultMeta.SetBounds(Ui.P(18), previewHost.Bottom + Ui.P(8), resultWidth - Ui.P(36), Ui.P(24));
            int actionY = previewHost.Bottom + Ui.P(38);
            int actionWidth = Math.Max(Ui.P(76), (resultWidth - Ui.P(56)) / 3);
            saveButton.SetBounds(Ui.P(20), actionY, actionWidth, Ui.P(44));
            copyButton.SetBounds(Ui.P(28) + actionWidth, actionY, actionWidth, Ui.P(44));
            openButton.SetBounds(Ui.P(36) + actionWidth * 2, actionY, actionWidth, Ui.P(44));
            percentLabel.SetBounds(Ui.P(18), Math.Max(Ui.P(84), height / 2 - Ui.P(110)), resultWidth - Ui.P(36), Ui.P(68));
            stageLabel.SetBounds(Ui.P(18), percentLabel.Bottom + Ui.P(6), resultWidth - Ui.P(36), Ui.P(26));
            progressBar.SetBounds(Ui.P(24), stageLabel.Bottom + Ui.P(20), resultWidth - Ui.P(48), Ui.P(10));
            progressSub.SetBounds(Ui.P(18), progressBar.Bottom + Ui.P(10), resultWidth - Ui.P(36), Ui.P(24));
        }

        private void ShowDownloadMenu()
        {
            if (busy) return;

            ContextMenuStrip menu = new ContextMenuStrip();
            menu.ShowImageMargin = false;
            menu.ShowCheckMargin = false;
            menu.Font = Ui.Base;
            menu.BackColor = Ui.Card;
            menu.ForeColor = Ui.Text;
            menu.Renderer = new MenuRenderer();

            AddMenuItem(menu, "Скачать видео и музыку",
                delegate { OpenMediaDownload(false); });

            menu.Show(downloadsButton, new Point(0, downloadsButton.Height + Ui.P(4)));
        }

        private static void AddMenuItem(ContextMenuStrip menu, string text, EventHandler click)
        {
            ToolStripMenuItem item = new ToolStripMenuItem(text);
            item.ForeColor = Ui.Text;
            item.BackColor = Ui.Card;
            item.Padding = new Padding(Ui.P(10), Ui.P(5), Ui.P(10), Ui.P(5));
            item.Click += click;
            menu.Items.Add(item);
        }

        private void OpenMediaDownload(bool spotify)
        {
            if (busy) return;
            using (MediaDownloadForm dialog = new MediaDownloadForm(spotify))
            {
                dialog.ShowDialog(this);
            }
        }

        /// <summary>Открывает ссылку в браузере по умолчанию.</summary>
        private void OpenLink(string url)
        {
            try
            {
                System.Diagnostics.Process.Start(
                    new System.Diagnostics.ProcessStartInfo(url) { UseShellExecute = true });
            }
            catch (Exception ex)
            {
                MessageBox.Show(this, "Не удалось открыть ссылку: " + ex.Message,
                    Program.AppName, MessageBoxButtons.OK, MessageBoxIcon.Information);
            }
        }

        private sealed class MenuRenderer : ToolStripProfessionalRenderer
        {
            public MenuRenderer() : base(new MenuColors()) { }

            protected override void OnRenderToolStripBackground(ToolStripRenderEventArgs e)
            {
                using (SolidBrush brush = new SolidBrush(Ui.Card))
                {
                    e.Graphics.FillRectangle(brush, e.AffectedBounds);
                }
            }

            protected override void OnRenderMenuItemBackground(ToolStripItemRenderEventArgs e)
            {
                if (!e.Item.Selected) return;
                using (SolidBrush brush = new SolidBrush(Ui.Track))
                {
                    e.Graphics.FillRectangle(brush, new Rectangle(Point.Empty, e.Item.Size));
                }
            }

            protected override void OnRenderItemText(ToolStripItemTextRenderEventArgs e)
            {
                e.TextColor = e.Item.Enabled ? Ui.Text : Ui.Faint;
                base.OnRenderItemText(e);
            }
        }

        private sealed class MenuColors : ProfessionalColorTable
        {
            public override Color ToolStripDropDownBackground { get { return Ui.Card; } }
            public override Color MenuBorder { get { return Ui.Border; } }
            public override Color MenuItemBorder { get { return Ui.Border; } }
            public override Color MenuItemSelected { get { return Ui.Track; } }
            public override Color ImageMarginGradientBegin { get { return Ui.Card; } }
            public override Color ImageMarginGradientMiddle { get { return Ui.Card; } }
            public override Color ImageMarginGradientEnd { get { return Ui.Card; } }
            public override Color SeparatorDark { get { return Ui.Border; } }
            public override Color SeparatorLight { get { return Ui.Border; } }
        }

    }

    internal sealed class EmptyState : UiControl
    {
        public EmptyState()
        {
            Cursor = Cursors.Default;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;

            if (Ui.Gta6)
            {
                // Пальмы и чайки вокруг пустого результата.
                Ui.DrawPalm(g, Width * 0.13f, Height * 0.98f, Height * 0.34f,
                    Color.FromArgb(74, Ui.Accent), -0.08f);
                Ui.DrawPalm(g, Width * 0.87f, Height * 0.98f, Height * 0.27f,
                    Color.FromArgb(58, Ui.Accent), 0.10f);
                Ui.DrawGull(g, Width * 0.36f, Height * 0.13f, Ui.P(9),
                    Color.FromArgb(110, Ui.Accent));
                Ui.DrawGull(g, Width * 0.50f, Height * 0.09f, Ui.P(6),
                    Color.FromArgb(90, Ui.Accent));
                Ui.DrawGull(g, Width * 0.63f, Height * 0.16f, Ui.P(8),
                    Color.FromArgb(100, Ui.Accent));
            }
            else if (Ui.Holiday)
            {
                if (Ui.NewYear)
                {
                    Ui.DrawSnowflake(g, Width - Ui.P(28), Ui.P(28), Ui.P(20),
                        Color.FromArgb(120, Ui.Accent), Math.Max(1.2f, Ui.P(1.5)));
                    Ui.DrawSnowflake(g, Ui.P(28), Ui.P(46), Ui.P(12),
                        Color.FromArgb(105, Ui.Accent), Math.Max(1.1f, Ui.P(1.3)));
                    Ui.DrawSnowflake(g, Width - Ui.P(72), Ui.P(88), Ui.P(9),
                        Color.FromArgb(95, Ui.Accent), Math.Max(1f, Ui.P(1.2)));
                    Ui.DrawSnowflake(g, Width - Ui.P(34), Ui.P(142), Ui.P(8),
                        Color.FromArgb(90, Ui.Accent), Math.Max(1f, Ui.P(1.1)));
                }
                else
                {
                    Rectangle pumpkin = new Rectangle(
                        Width - Ui.P(62), Ui.P(20), Ui.P(38), Ui.P(32));
                    Ui.DrawPumpkin(g, pumpkin,
                        Color.FromArgb(140, Ui.Accent), Ui.Bg);
                    Ui.DrawLeaf(g, Ui.P(26), Ui.P(58), Ui.P(20),
                        Color.FromArgb(135, Ui.Accent), -28f);
                    Ui.DrawLeaf(g, Width - Ui.P(92), Ui.P(74), Ui.P(15),
                        Color.FromArgb(120, Ui.Accent), 40f);
                    Ui.DrawLeaf(g, Width - Ui.P(30), Ui.P(126), Ui.P(12),
                        Color.FromArgb(110, Ui.Accent), 18f);
                    Ui.DrawLeaf(g, Ui.P(58), Ui.P(24), Ui.P(11),
                        Color.FromArgb(110, Ui.Accent), 56f);
                    Ui.DrawLeaf(g, Width - Ui.P(26), Ui.P(210), Ui.P(10),
                        Color.FromArgb(100, Ui.Accent), -64f);
                }
            }
            else if (Ui.Sakura)
            {
                Ui.DrawBlossom(g, Width - Ui.P(30), Ui.P(30), Ui.P(14),
                    Color.FromArgb(130, Ui.Accent), Color.FromArgb(150, 255, 220, 130));
                Ui.DrawPetal(g, Ui.P(30), Ui.P(70), Ui.P(10),
                    Color.FromArgb(125, Ui.Accent), -30f);
                Ui.DrawPetal(g, Width - Ui.P(76), Ui.P(92), Ui.P(8),
                    Color.FromArgb(115, Ui.Accent), 40f);
                Ui.DrawPetal(g, Width - Ui.P(36), Ui.P(150), Ui.P(7),
                    Color.FromArgb(100, Ui.Accent), -60f);
            }
            else if (Ui.Summer)
            {
                Ui.DrawSun(g, Width - Ui.P(34), Ui.P(34), Ui.P(13),
                    Color.FromArgb(130, Ui.Accent));
                Ui.DrawGull(g, Ui.P(34), Ui.P(60), Ui.P(10),
                    Color.FromArgb(120, Ui.Accent));
                Ui.DrawGull(g, Ui.P(64), Ui.P(42), Ui.P(7),
                    Color.FromArgb(100, Ui.Accent));
                Ui.DrawWave(g, Width - Ui.P(110), Ui.P(120), Ui.P(70), Ui.P(8),
                    Color.FromArgb(110, Ui.Accent));
            }

            int cx = Width / 2;
            int top = Ui.P(74);
            int bw = Ui.P(64);
            int bh = Ui.P(50);
            Rectangle box = new Rectangle(cx - bw / 2, top, bw, bh);
            Ui.FillRound(g, box, Ui.P(14), Ui.AccentSoft);

            Rectangle frame = new Rectangle(box.X + Ui.P(15), box.Y + Ui.P(12),
                box.Width - Ui.P(30), box.Height - Ui.P(24));
            using (Pen pen = new Pen(Ui.Accent, 1.6f))
            {
                pen.LineJoin = LineJoin.Round;
                g.DrawRectangle(pen, frame);
                g.DrawEllipse(pen, frame.X + Ui.P(3), frame.Y + Ui.P(3), Ui.P(6), Ui.P(6));
                Point[] hills = new Point[]
                {
                    new Point(frame.X + Ui.P(2), frame.Bottom - Ui.P(3)),
                    new Point(frame.X + frame.Width / 2, frame.Y + frame.Height / 2 + Ui.P(2)),
                    new Point(frame.Right - Ui.P(3), frame.Bottom - Ui.P(3))
                };
                g.DrawLines(pen, hills);
            }

            int textTop = top + bh + Ui.P(24);
            Ui.Write(g, "Здесь появится GIF", Ui.Semi,
                new Rectangle(Ui.P(16), textTop, Width - Ui.P(32), Ui.P(24)),
                Ui.Text, Ui.CenterMid);
            Ui.Write(g, "Настройте параметры и нажмите «Сделать GIF»", Ui.Small,
                new Rectangle(Ui.P(16), textTop + Ui.P(26), Width - Ui.P(32), Ui.P(18)),
                Ui.Muted, Ui.CenterMid);
        }
    }
}
