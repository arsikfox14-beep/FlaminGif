using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Net;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;
using System.Windows.Forms;

namespace FlaminGif
{
    internal sealed class Announcement
    {
        public string Id = "";
        public string Date = "";
        public string Title = "";
        public string Text = "";
        public string TitleEn = "";
        public string TextEn = "";
        public string Version = "";
    }

    /// <summary>
    /// Объявления из announcements.json в GitHub-репозитории проекта.
    /// Файл читается при запуске; история хранится в самом приложении.
    /// </summary>
    internal static class Announcements
    {
        public const string Url =
            "https://raw.githubusercontent.com/arsikfox14-beep/FlaminGif/main/announcements.json";

        static Announcements()
        {
            try
            {
                ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
            }
            catch { }
        }

        public const string ReadmeUrl =
            "https://raw.githubusercontent.com/arsikfox14-beep/FlaminGif/main/README.md";

        /// <summary>Объявления из announcements.json плюс записи «Обновления» из README на GitHub.</summary>
        public static List<Announcement> Fetch()
        {
            List<Announcement> result = new List<Announcement>();
            try { result = FetchJson(); } catch { }
            HashSet<string> versions = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            for (int i = 0; i < result.Count; i++)
                if (result[i].Version.Length > 0) versions.Add(result[i].Version);

            List<Announcement> changes = new List<Announcement>();
            try { changes = ParseChangelog(FetchText(ReadmeUrl)); } catch { }
            for (int i = 0; i < changes.Count; i++)
                if (!versions.Contains(changes[i].Version)) result.Add(changes[i]);
            return SortNewestFirst(result);
        }

        /// <summary>Новые версии сверху; записи без версии остаются внизу в исходном порядке.</summary>
        internal static List<Announcement> SortNewestFirst(List<Announcement> items)
        {
            List<Announcement> sorted = new List<Announcement>(items);
            List<int> order = new List<int>();
            for (int i = 0; i < sorted.Count; i++) order.Add(i);
            order.Sort(delegate(int x, int y)
            {
                System.Version a = ParseVersion(sorted[x].Version);
                System.Version b = ParseVersion(sorted[y].Version);
                if (a == null && b == null) return x.CompareTo(y);
                if (a == null) return 1;
                if (b == null) return -1;
                int byVersion = b.CompareTo(a);
                return byVersion != 0 ? byVersion : x.CompareTo(y);
            });
            List<Announcement> result = new List<Announcement>();
            for (int i = 0; i < order.Count; i++) result.Add(sorted[order[i]]);
            return result;
        }

        private static System.Version ParseVersion(string value)
        {
            System.Version version;
            return System.Version.TryParse(value ?? "", out version) ? version : null;
        }

        /// <summary>Строки вида «- **5.6** — текст» из раздела обновлений README.</summary>
        internal static List<Announcement> ParseChangelog(string markdown)
        {
            List<Announcement> result = new List<Announcement>();
            if (string.IsNullOrEmpty(markdown)) return result;
            Regex line = new Regex(@"^- \*\*(\d+(?:\.\d+)+)\*\*\s*[—-]\s*(.+)$",
                RegexOptions.Multiline);
            MatchCollection matches = line.Matches(markdown);
            for (int i = 0; i < matches.Count; i++)
            {
                string version = matches[i].Groups[1].Value;
                Announcement item = new Announcement();
                item.Id = "readme-" + version;
                item.Version = version;
                item.Title = "FlaminGif " + version;
                item.TitleEn = item.Title;
                item.Text = matches[i].Groups[2].Value.Trim();
                result.Add(item);
            }
            return result;
        }

        private static string FetchText(string url)
        {
            HttpWebRequest request = (HttpWebRequest)WebRequest.Create(
                url + "?t=" + DateTime.UtcNow.Ticks.ToString(
                    System.Globalization.CultureInfo.InvariantCulture));
            request.Method = "GET";
            request.Timeout = 8000;
            request.ReadWriteTimeout = 8000;
            request.UserAgent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";
            using (HttpWebResponse response = (HttpWebResponse)request.GetResponse())
            using (StreamReader reader = new StreamReader(
                response.GetResponseStream(), Encoding.UTF8))
            {
                return reader.ReadToEnd();
            }
        }

        private static List<Announcement> FetchJson()
        {
            try
            {
                HttpWebRequest request = (HttpWebRequest)WebRequest.Create(
                    Url + "?t=" + DateTime.UtcNow.Ticks.ToString(
                        System.Globalization.CultureInfo.InvariantCulture));
                request.Method = "GET";
                request.Timeout = 8000;
                request.ReadWriteTimeout = 8000;
                request.UserAgent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";
                request.Accept = "application/json";
                request.Headers["Cache-Control"] = "no-cache";
                using (HttpWebResponse response = (HttpWebResponse)request.GetResponse())
                using (StreamReader reader = new StreamReader(
                    response.GetResponseStream(), Encoding.UTF8))
                {
                    return Parse(reader.ReadToEnd());
                }
            }
            catch
            {
                return new List<Announcement>();
            }
        }

        internal static List<Announcement> Parse(string json)
        {
            List<Announcement> result = new List<Announcement>();
            if (string.IsNullOrEmpty(json)) return result;

            try
            {
                JavaScriptSerializer serializer = new JavaScriptSerializer();
                serializer.MaxJsonLength = 8 * 1024 * 1024;
                object root = serializer.DeserializeObject(json);
                object[] list = null;
                Dictionary<string, object> map = root as Dictionary<string, object>;
                if (map != null)
                {
                    list = Get(map, "announcements") as object[];
                    if (list == null)
                    {
                        object single = map;
                        list = new object[] { single };
                    }
                }
                else
                {
                    list = root as object[];
                }

                if (list == null) return result;
                for (int i = 0; i < list.Length; i++)
                {
                    Dictionary<string, object> item =
                        list[i] as Dictionary<string, object>;
                    if (item == null) continue;
                    Announcement announcement = new Announcement();
                    announcement.Id = Str(Get(item, "id")).Trim();
                    announcement.Date = Str(Get(item, "date")).Trim();
                    announcement.Title = Str(Get(item, "title")).Trim();
                    announcement.Text = Str(Get(item, "text")).Trim();
                    announcement.TitleEn = Str(Get(item, "title_en")).Trim();
                    announcement.TextEn = Str(Get(item, "text_en")).Trim();
                    announcement.Version = Str(Get(item, "version")).Trim();
                    if (announcement.Title.Length == 0) continue;
                    if (announcement.Id.Length == 0)
                    {
                        announcement.Id = (announcement.Date + "-" +
                            announcement.Title).GetHashCode().ToString("x");
                    }
                    result.Add(announcement);
                }
            }
            catch
            {
            }

            result.Sort(delegate(Announcement a, Announcement b)
            {
                return string.Compare(b.Date, a.Date, StringComparison.Ordinal);
            });
            return result;
        }

        public static HashSet<string> SeenIds()
        {
            HashSet<string> seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            string value = AppSettings.Get("announcements.seen", "");
            string[] parts = value.Split(new char[] { ',' },
                StringSplitOptions.RemoveEmptyEntries);
            for (int i = 0; i < parts.Length; i++)
            {
                string id = parts[i].Trim();
                if (id.Length > 0) seen.Add(id);
            }
            return seen;
        }

        public static void MarkSeen(List<Announcement> items)
        {
            if (items == null || items.Count == 0) return;
            HashSet<string> seen = SeenIds();
            for (int i = 0; i < items.Count; i++)
                if (items[i] != null && items[i].Id.Length > 0)
                    seen.Add(items[i].Id);
            AppSettings.Set("announcements.seen",
                string.Join(",", new List<string>(seen).ToArray()));
        }

        private static object Get(Dictionary<string, object> map, string key)
        {
            if (map == null) return null;
            object value;
            return map.TryGetValue(key, out value) ? value : null;
        }

        private static string Str(object value)
        {
            return value == null ? "" : Convert.ToString(value,
                System.Globalization.CultureInfo.InvariantCulture);
        }
    }

    internal sealed class AnnouncementsForm : ThemedForm
    {
        public AnnouncementsForm(List<Announcement> items)
        {
            bool en = Loc.IsEnglish;
            Text = (en ? "Announcements — " : "Объявления — ") + Program.AppName;
            BackColor = Ui.Bg;
            Font = Ui.Base;
            ClientSize = new Size(Ui.P(540), Ui.P(470));
            FormBorderStyle = FormBorderStyle.FixedSingle;
            MaximizeBox = false;
            MinimizeBox = false;
            ShowInTaskbar = false;
            StartPosition = FormStartPosition.CenterParent;
            DoubleBuffered = true;
            try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { }

            Controls.Add(MakeLabel(Loc.T("Объявления"), Ui.H1, Ui.Text, 24, 14, 480, 30));
            Controls.Add(MakeLabel(Loc.T("История уведомлений"), Ui.Small, Ui.Muted,
                24, 44, 480, 18));

            Panel panel = new Panel();
            panel.SetBounds(Ui.P(24), Ui.P(72), Ui.P(492), Ui.P(330));
            panel.AutoScroll = true;
            panel.BackColor = Ui.Bg;
            Controls.Add(panel);

            int y = 4;
            if (items == null || items.Count == 0)
            {
                panel.Controls.Add(MakeLabel(Loc.T("Пока нет объявлений."), Ui.Small,
                    Ui.Muted, 4, y, 460, 22));
            }
            else
            {
                for (int i = 0; i < items.Count; i++)
                {
                    Announcement item = items[i];
                    string date = item.Date.Length > 0 ? item.Date : "";
                    if (date.Length > 0)
                    {
                        panel.Controls.Add(MakeLabel(date, Ui.Tiny, Ui.Faint,
                            4, y, 460, 16));
                        y += 18;
                    }
                    string titleText = en && item.TitleEn.Length > 0
                        ? item.TitleEn : item.Title;
                    string bodyText = en && item.TextEn.Length > 0
                        ? item.TextEn : item.Text;
                    Label title = MakeLabel(titleText, Ui.Semi, Ui.Text,
                        4, y, 460, 22);
                    panel.Controls.Add(title);
                    y += 24;

                    int width = Ui.P(456);
                    Size size = TextRenderer.MeasureText(bodyText, Ui.Small,
                        new Size(width, 2000),
                        TextFormatFlags.WordBreak | TextFormatFlags.TextBoxControl);
                    int height = Math.Max(20, size.Height + 4);
                    Label body = MakeLabel(bodyText, Ui.Small, Ui.Muted,
                        4, y, 456, 0);
                    body.AutoSize = false;
                    body.Height = height;
                    panel.Controls.Add(body);
                    y += height + 10;

                    Label line = new Label();
                    line.BackColor = Ui.Border;
                    line.SetBounds(Ui.P(4), Ui.P(y), Ui.P(456), Math.Max(1, Ui.P(1)));
                    panel.Controls.Add(line);
                    y += 14;
                }
            }

            PillButton close = new PillButton();
            close.Ghost = true;
            close.Text = Loc.T("Закрыть");
            close.Font = Ui.Bold;
            close.SetBounds(Ui.P(24), Ui.P(416), Ui.P(492), Ui.P(40));
            close.Click += delegate { Close(); };
            Controls.Add(close);
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            Ui.ApplyTitleBar(Handle);
        }

        private static Label MakeLabel(string text, Font font, Color color,
            int x, int y, int width, int height)
        {
            Label label = new Label();
            label.Text = text;
            label.Font = font;
            label.ForeColor = color;
            label.BackColor = Color.Transparent;
            label.UseMnemonic = false;
            label.Tag = Ui.RoleOf(color);
            label.TextAlign = ContentAlignment.TopLeft;
            label.SetBounds(Ui.P(x), Ui.P(y), Ui.P(width), Ui.P(height));
            return label;
        }
    }
}
