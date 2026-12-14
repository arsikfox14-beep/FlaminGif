using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace FlaminGif
{
    internal sealed class MediaDownloadForm : ThemedForm
    {
        private readonly bool spotify;
        private FlatInput urlInput;
        private FlatInput folderInput;
        private PillButton pasteButton;
        private PillButton chooseButton;
        private PillButton videoPill;
        private PillButton audioPill;
        private PillButton wavPill;
        private PillButton downloadButton;
        private PillButton cancelButton;
        private Label percentLabel;
        private Label stageLabel;
        private SlimBar progressBar;

        private bool audio;
        private string audioFormat = "mp3";
        private string quality = "best";
        private Label qualityLabel;
        private PillButton[] qualityPills;
        private string[] qualityKeys;
        private bool working;
        private string selectedFolder = "";
        private int lastPercent = -1;
        private int lastTick;
        private MediaDownloader downloader;
        private TikTokDownloader tiktok;
        private string tiktokFolder = "";

        public readonly List<string> SavedFiles = new List<string>();
        public string SavedFolder = "";

        public MediaDownloadForm(bool spotify)
        {
            this.spotify = spotify;
            this.audio = spotify;
            BuildUi();
        }

        private void BuildUi()
        {
            SuspendLayout();

            Text = spotify ? "Скачать музыку из Spotify" : "Скачать видео или музыку";
            BackColor = Ui.Bg;
            Font = Ui.Base;
            AutoScaleMode = AutoScaleMode.None;
            ClientSize = new Size(Ui.P(560), Ui.P(spotify ? 368 : 422));
            FormBorderStyle = FormBorderStyle.FixedSingle;
            MaximizeBox = false;
            MinimizeBox = false;
            ShowInTaskbar = false;
            StartPosition = FormStartPosition.CenterParent;
            DoubleBuffered = true;
            try
            {
                Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
            }
            catch { }

            Controls.Add(MakeLabel(spotify ? "Скачать музыку из Spotify" : "Скачать видео или музыку",
                Ui.H1, Ui.Text, 24, 20, 512, 30));
            Controls.Add(MakeLabel(
                spotify
                    ? "Трек, альбом или плейлист · находим на YouTube и сохраняем в MP3 или WAV"
                    : "YouTube, TikTok, SoundCloud, VK и другие сайты · нужен интернет",
                Ui.Small, Ui.Muted, 24, 52, 512, 18));

            urlInput = new FlatInput();
            urlInput.SetBounds(Ui.P(24), Ui.P(84), Ui.P(400), Ui.P(40));
            urlInput.Placeholder = spotify
                ? "https://open.spotify.com/track/…"
                : "https://www.youtube.com/watch?v=…";
            urlInput.Box.KeyDown += delegate(object sender, KeyEventArgs e)
            {
                if (e.KeyCode == Keys.Enter)
                {
                    e.SuppressKeyPress = true;
                    StartDownload();
                }
            };
            Controls.Add(urlInput);

            pasteButton = new PillButton();
            pasteButton.Ghost = true;
            pasteButton.Text = "Вставить";
            pasteButton.Font = Ui.Small;
            pasteButton.SetBounds(Ui.P(432), Ui.P(84), Ui.P(104), Ui.P(40));
            pasteButton.Click += delegate { PasteLink(); };
            Controls.Add(pasteButton);

            Controls.Add(MakeLabel("Формат", Ui.Small, Ui.Muted, 24, 136, 200, 18));

            videoPill = new PillButton();
            videoPill.Text = "Видео MP4";
            videoPill.Font = Ui.Small;
            videoPill.SetBounds(Ui.P(24), Ui.P(156), Ui.P(248), Ui.P(34));
            videoPill.Click += delegate { audio = false; audioFormat = "mp4"; UpdateFormat(); };
            Controls.Add(videoPill);

            audioPill = new PillButton();
            audioPill.Text = "Музыка MP3";
            audioPill.Font = Ui.Small;
            audioPill.SetBounds(Ui.P(288), Ui.P(156), Ui.P(248), Ui.P(34));
            audioPill.Click += delegate { audio = true; audioFormat = "mp3"; UpdateFormat(); };
            Controls.Add(audioPill);

            wavPill = new PillButton();
            wavPill.Text = "WAV · 1411 кбит/с";
            wavPill.Font = Ui.Small;
            wavPill.SetBounds(Ui.P(288), Ui.P(156), Ui.P(248), Ui.P(34));
            wavPill.Visible = false;
            wavPill.Click += delegate { audio = true; audioFormat = "wav"; UpdateFormat(); };
            Controls.Add(wavPill);

            if (spotify)
            {
                videoPill.Visible = false;
                audioPill.Text = "MP3 · 320 кбит/с";
                audioPill.SetBounds(Ui.P(24), Ui.P(156), Ui.P(248), Ui.P(34));
                wavPill.SetBounds(Ui.P(288), Ui.P(156), Ui.P(248), Ui.P(34));
                wavPill.Visible = true;
            }
            else
            {
                qualityLabel = MakeLabel("Качество видео", Ui.Small, Ui.Muted, 24, 200, 300, 18);
                Controls.Add(qualityLabel);
                qualityKeys = new string[] { "best", "1080", "720", "480", "360" };
                string[] texts = new string[] { "Лучшее", "1080p", "720p", "480p", "360p" };
                qualityPills = new PillButton[qualityKeys.Length];
                for (int i = 0; i < qualityKeys.Length; i++)
                {
                    PillButton pill = new PillButton();
                    pill.Text = texts[i];
                    pill.Font = Ui.Small;
                    pill.SetBounds(Ui.P(24 + i * 100), Ui.P(220), Ui.P(92), Ui.P(34));
                    string key = qualityKeys[i];
                    pill.Click += delegate { quality = key; UpdateFormat(); };
                    Controls.Add(pill);
                    qualityPills[i] = pill;
                }
            }

            int folderLabelY = spotify ? 198 : 264;
            int folderY = spotify ? 218 : 284;
            int progressY = spotify ? 268 : 334;
            int percentY = spotify ? 258 : 324;
            int stageY = spotify ? 278 : 344;
            int buttonY = spotify ? 300 : 366;

            Controls.Add(MakeLabel("Куда сохранить", Ui.Small, Ui.Muted, 24, folderLabelY, 300, 18));

            folderInput = new FlatInput();
            folderInput.SetBounds(Ui.P(24), Ui.P(folderY), Ui.P(400), Ui.P(40));
            folderInput.Box.ReadOnly = true;
            Controls.Add(folderInput);

            chooseButton = new PillButton();
            chooseButton.Ghost = true;
            chooseButton.Text = "Выбрать";
            chooseButton.Font = Ui.Small;
            chooseButton.SetBounds(Ui.P(432), Ui.P(folderY), Ui.P(104), Ui.P(40));
            chooseButton.Click += delegate { ChooseFolder(); };
            Controls.Add(chooseButton);

            progressBar = new SlimBar();
            progressBar.SetBounds(Ui.P(24), Ui.P(progressY), Ui.P(420), Ui.P(6));
            progressBar.Visible = false;
            Controls.Add(progressBar);

            percentLabel = MakeLabel("", Ui.Small, Ui.Accent, 452, percentY, 84, 18);
            percentLabel.TextAlign = ContentAlignment.MiddleRight;
            percentLabel.Visible = false;
            Controls.Add(percentLabel);

            stageLabel = MakeLabel("", Ui.Tiny, Ui.Muted, 24, stageY, 512, 18);
            stageLabel.AutoEllipsis = true;
            stageLabel.Visible = false;
            Controls.Add(stageLabel);

            downloadButton = new PillButton();
            downloadButton.Accent = true;
            downloadButton.Text = "Скачать";
            downloadButton.Font = Ui.Bold;
            downloadButton.SetBounds(Ui.P(24), Ui.P(buttonY), Ui.P(248), Ui.P(44));
            downloadButton.Click += delegate { StartDownload(); };
            Controls.Add(downloadButton);

            cancelButton = new PillButton();
            cancelButton.Ghost = true;
            cancelButton.Text = "Закрыть";
            cancelButton.SetBounds(Ui.P(288), Ui.P(buttonY), Ui.P(248), Ui.P(44));
            cancelButton.Click += delegate
            {
                if (working)
                {
                    CancelWork();
                    SetStatus("Останавливаем…", false);
                }
                else
                {
                    Close();
                }
            };
            Controls.Add(cancelButton);

            selectedFolder = SavePaths.Desktop();
            folderInput.Value = selectedFolder;
            UpdateFormat();

            ResumeLayout(false);
        }

        private static Label MakeLabel(string text, Font font, Color color,
            int x, int y, int w, int h)
        {
            Label label = new Label();
            label.Text = text;
            label.Font = font;
            label.ForeColor = color;
            label.BackColor = Color.Transparent;
            label.UseMnemonic = false;
            label.Tag = Ui.RoleOf(color);
            label.SetBounds(Ui.P(x), Ui.P(y), Ui.P(w), Ui.P(h));
            label.TextAlign = ContentAlignment.MiddleLeft;
            return label;
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            Ui.ApplyTitleBar(Handle);
        }

        protected override void OnShown(EventArgs e)
        {
            base.OnShown(e);
            try
            {
                if (Clipboard.ContainsText())
                {
                    string text = Clipboard.GetText().Trim();
                    bool isSpotify = SpotifyLinks.LooksLike(text);
                    if ((spotify && isSpotify) || (!spotify && !isSpotify && LooksLikeWeb(text)))
                    {
                        urlInput.Value = text;
                    }
                }
            }
            catch { }
            urlInput.Box.Focus();
        }

        protected override void OnFormClosing(FormClosingEventArgs e)
        {
            CancelWork();
            base.OnFormClosing(e);
        }

        private void CancelWork()
        {
            if (downloader != null) downloader.Cancel();
            if (tiktok != null) tiktok.Cancel();
        }

        private static bool LooksLikeWeb(string text)
        {
            return !string.IsNullOrEmpty(text)
                && (text.StartsWith("http://", StringComparison.OrdinalIgnoreCase)
                    || text.StartsWith("https://", StringComparison.OrdinalIgnoreCase));
        }

        private void UpdateFormat()
        {
            videoPill.Active = !audio && !spotify;
            audioPill.Active = audio && (!spotify || audioFormat == "mp3");
            wavPill.Active = spotify && audio && audioFormat == "wav";

            // Перерисовываем все кнопки, чтобы ни одна не осталась «нажатой».
            videoPill.Invalidate();
            audioPill.Invalidate();
            wavPill.Invalidate();

            if (qualityPills != null && qualityKeys != null)
            {
                bool enabled = !audio && !spotify;
                for (int i = 0; i < qualityPills.Length; i++)
                {
                    qualityPills[i].Enabled = enabled;
                    qualityPills[i].Active = enabled && qualityKeys[i] == quality;
                    qualityPills[i].Invalidate();
                }
            }
            if (qualityLabel != null)
                qualityLabel.ForeColor = (!audio && !spotify) ? Ui.Muted : Ui.Faint;
        }

        private void PasteLink()
        {
            try
            {
                if (Clipboard.ContainsText()) urlInput.Value = Clipboard.GetText().Trim();
            }
            catch { }
            urlInput.Box.Focus();
        }

        private void ChooseFolder()
        {
            using (FolderBrowserDialog dialog = new FolderBrowserDialog())
            {
                dialog.Description = "Куда сохранить скачанные файлы";
                dialog.ShowNewFolderButton = true;
                if (Directory.Exists(selectedFolder)) dialog.SelectedPath = selectedFolder;
                if (dialog.ShowDialog(this) != DialogResult.OK) return;
                selectedFolder = dialog.SelectedPath;
                folderInput.Value = selectedFolder;
            }
        }

        private static string NormalizeLink(string url)
        {
            string value = (url ?? "").Trim();
            if (value.Length == 0) return value;
            if (value.StartsWith("spotify:", StringComparison.OrdinalIgnoreCase)) return value;
            if (value.StartsWith("//", StringComparison.Ordinal)) value = "https:" + value;
            else if (value.IndexOf("://", StringComparison.Ordinal) < 0)
            {
                value = "https://" + value.TrimStart('/');
            }
            value = value.Replace("https://www.spotify.com/", "https://open.spotify.com/");
            value = value.Replace("http://www.spotify.com/", "https://open.spotify.com/");
            value = value.Replace("https://spotify.com/", "https://open.spotify.com/");
            value = value.Replace("http://spotify.com/", "https://open.spotify.com/");
            return value;
        }

        private void StartDownload()
        {
            if (working) return;

            string url = urlInput.Value.Trim();
            if (url.Length == 0)
            {
                SetStatus(spotify ? "Вставьте ссылку Spotify." : "Вставьте ссылку на видео или музыку.", true);
                return;
            }
            url = NormalizeLink(url);
            urlInput.Value = url;
            bool yandex = YandexLinks.LooksLike(url);
            if (yandex && !spotify)
            {
                audio = true;
                audioFormat = "mp3";
                UpdateFormat();
            }
            if (!LooksLikeWeb(url) && !url.StartsWith("spotify:", StringComparison.OrdinalIgnoreCase))
            {
                SetStatus("Это не похоже на ссылку.", true);
                return;
            }
            if (spotify && !SpotifyLinks.LooksLike(url))
            {
                SetStatus("Нужна ссылка Spotify: трек, альбом или плейлист.", true);
                return;
            }
            if (spotify && yandex)
            {
                SetStatus("Это Яндекс Музыка — откройте «Скачать» → «YouTube и другие сайты».", true);
                return;
            }
            if (!spotify && SpotifyLinks.LooksLike(url))
            {
                SetStatus("Это ссылка Spotify — закройте окно и выберите «Музыка из Spotify».", true);
                return;
            }

            if (string.IsNullOrEmpty(selectedFolder) || !Directory.Exists(selectedFolder))
            {
                SetStatus("Выберите папку для сохранения.", true);
                return;
            }

            working = true;
            SetBusy(true);
            lastPercent = -1;
            lastTick = 0;
            progressBar.Value = 0;
            progressBar.Visible = true;
            percentLabel.Visible = false;
            tiktokFolder = "";
            SetStatus(spotify ? "Получаем список треков…"
                : (yandex ? "Получаем данные Яндекс Музыки…" : "Готовимся…"), false);

            // TikTok качаем своим способом: yt-dlp часто упирается в блокировку.
            if (!spotify && TikTok.LooksLikeUrl(url))
            {
                StartTikTok(url);
                return;
            }

            downloader = new MediaDownloader();
            MediaDownloader active = downloader;
            string captured = url;
            bool capturedAudio = audio;
            string capturedFormat = audioFormat;
            string folder = selectedFolder;

            Task.Factory.StartNew(delegate
            {
                return active.Download(captured, spotify, capturedAudio, capturedFormat,
                    folder, quality, ReportProgress);
            }).ContinueWith(delegate(Task<List<string>> task)
            {
                if (IsDisposed || !IsHandleCreated) return;
                try
                {
                    BeginInvoke((MethodInvoker)delegate { OnDone(task, folder); });
                }
                catch { }
            });
        }

        /// <summary>TikTok качаем напрямую (или через зеркало), в выбранную папку.</summary>
        private void StartTikTok(string url)
        {
            SetStage("Получаем ссылку TikTok…", -1);

            tiktok = new TikTokDownloader();
            TikTokDownloader active = tiktok;
            string captured = url;
            string folder = selectedFolder;

            Task.Factory.StartNew(delegate
            {
                TikTokInfo info = TikTok.Resolve(captured);
                string safe = MediaDownloader.SanitizeFolderName(info.SuggestedName);

                if (info.IsPhotoPost)
                {
                    string target = UniqueFolder(Path.Combine(folder, safe));
                    tiktokFolder = target;
                    active.Download(info, target, ReportProgress);
                    return new List<string> { Path.Combine(target, "photo_01.jpg") };
                }

                string file = UniqueFile(folder, safe);
                tiktokFolder = folder;
                active.Download(info, file, ReportProgress);
                return new List<string> { file };
            }).ContinueWith(delegate(Task<List<string>> task)
            {
                if (IsDisposed || !IsHandleCreated) return;
                try
                {
                    BeginInvoke((MethodInvoker)delegate { OnDone(task, folder); });
                }
                catch { }
            });
        }

        private static string UniqueFile(string folder, string name)
        {
            string path = Path.Combine(folder, name);
            if (!File.Exists(path)) return path;

            string baseName = Path.GetFileNameWithoutExtension(name);
            string ext = Path.GetExtension(name);
            for (int i = 2; i < 1000; i++)
            {
                path = Path.Combine(folder, baseName + " (" + i + ")" + ext);
                if (!File.Exists(path)) return path;
            }
            return Path.Combine(folder, baseName + "_" + DateTime.Now.ToString("HHmmss") + ext);
        }

        private static string UniqueFolder(string folder)
        {
            if (!Directory.Exists(folder)) return folder;
            for (int i = 2; i < 1000; i++)
            {
                string candidate = folder + " (" + i + ")";
                if (!Directory.Exists(candidate)) return candidate;
            }
            return folder + "_" + DateTime.Now.ToString("HHmmss");
        }

        private void ReportProgress(int percent, string stage)
        {
            int now = Environment.TickCount;
            if (percent >= 0 && percent < 100 && percent == lastPercent && now - lastTick < 160) return;
            lastPercent = percent;
            lastTick = now;

            try
            {
                BeginInvoke((MethodInvoker)delegate
                {
                    if (IsDisposed) return;
                    if (percent >= 0) progressBar.Value = Math.Max(0, Math.Min(100, percent));
                    SetStage(stage, percent);
                });
            }
            catch { }
        }

        private void OnDone(Task<List<string>> task, string folder)
        {
            if (task.IsFaulted)
            {
                Exception inner = task.Exception != null ? task.Exception.InnerException : null;
                if (inner is ConversionCancelledException ||
                    (inner is TikTokException &&
                     inner.Message.IndexOf("отмен", StringComparison.OrdinalIgnoreCase) >= 0))
                {
                    Reset("Отменено.", false);
                    return;
                }
                Reset(inner != null ? inner.Message : "Не удалось скачать файл.", true);
                return;
            }

            List<string> result = task.Result;
            if (result == null || result.Count == 0)
            {
                Reset("Ничего не скачалось.", true);
                return;
            }

            string saved = folder;
            if (downloader != null && !string.IsNullOrEmpty(downloader.LastFolder))
            {
                saved = downloader.LastFolder;
            }
            else if (!string.IsNullOrEmpty(tiktokFolder))
            {
                saved = tiktokFolder;
            }

            working = false;
            downloader = null;
            tiktok = null;
            SavedFiles.Clear();
            SavedFiles.AddRange(result);
            SavedFolder = saved;
            progressBar.Value = 100;
            progressBar.Visible = false;
            percentLabel.Visible = false;
            stageLabel.Visible = false;
            SetBusy(false);
            SetStatus("Готово: " + result.Count + " файл(ов).", false);

            DialogResult = DialogResult.OK;
            Close();
        }

        private void Reset(string message, bool error)
        {
            working = false;
            downloader = null;
            tiktok = null;
            tiktokFolder = "";
            SetBusy(false);
            progressBar.Visible = false;
            percentLabel.Visible = false;
            SetStatus(message, error);
        }

        private void SetBusy(bool busy)
        {
            urlInput.Enabled = !busy;
            pasteButton.Enabled = !busy;
            chooseButton.Enabled = !busy;
            videoPill.Enabled = !busy && !spotify;
            audioPill.Enabled = !busy;
            wavPill.Enabled = !busy && spotify;
            downloadButton.Enabled = !busy;
            downloadButton.Text = busy ? "Скачиваем…" : "Скачать";
            cancelButton.Text = busy ? "Отменить" : "Закрыть";
        }

        /// <summary>Сообщение показывается только внизу, рядом с полосой загрузки.</summary>
        private void SetStatus(string text, bool error)
        {
            stageLabel.ForeColor = error ? Ui.Bad : Ui.Muted;
            stageLabel.Tag = Ui.RoleOf(stageLabel.ForeColor);
            SetStage(text, -1);
        }

        /// <summary>Строка прогресса рядом с полосой загрузки: этап и процент.</summary>
        private void SetStage(string text, int percent)
        {
            stageLabel.Text = text ?? "";
            stageLabel.Visible = stageLabel.Text.Length > 0;
            percentLabel.Text = percent >= 0 ? percent + "%" : "";
            percentLabel.Visible = percent >= 0;
        }
    }
}
