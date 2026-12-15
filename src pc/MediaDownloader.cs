using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Net;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;

namespace FlaminGif
{
    internal sealed class MediaTrack
    {
        public string Title = "";
        public string Artist = "";
        public int DurationMs;

        public string Query
        {
            get { return (Artist + " " + Title).Trim(); }
        }
    }

    internal sealed class SpotifySelection
    {
        public List<MediaTrack> Tracks = new List<MediaTrack>();
        public string CollectionName = "";
    }

    internal static class SpotifyLinks
    {
        private static readonly Regex WebLink = new Regex(
            @"open\.spotify\.com/(?:intl-[a-z-]+/)?(track|album|playlist)/([A-Za-z0-9]+)",
            RegexOptions.IgnoreCase);
        private static readonly Regex UriLink = new Regex(
            @"spotify:(track|album|playlist):([A-Za-z0-9]+)",
            RegexOptions.IgnoreCase);

        static SpotifyLinks()
        {
            try
            {
                ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
            }
            catch { }
        }

        public static bool LooksLike(string url)
        {
            if (string.IsNullOrEmpty(url)) return false;
            return url.IndexOf("spotify.com", StringComparison.OrdinalIgnoreCase) >= 0
                || url.IndexOf("spoti.fi", StringComparison.OrdinalIgnoreCase) >= 0
                || url.IndexOf("spotify.link", StringComparison.OrdinalIgnoreCase) >= 0
                || url.StartsWith("spotify:", StringComparison.OrdinalIgnoreCase);
        }

        public static List<MediaTrack> Resolve(string url, Action<int, string> report)
        {
            return ResolveSelection(url, report).Tracks;
        }

        public static SpotifySelection ResolveSelection(string url, Action<int, string> report)
        {
            string embed = BuildEmbedUrl(url);
            report(-1, "Получаем данные из Spotify…");
            try
            {
                string html = Fetch(embed);
                return ParseSelection(html);
            }
            catch (ConversionException)
            {
                Match match = WebLink.Match(NormalizeUrl(url));
                if (match.Success && string.Equals(match.Groups[1].Value, "track",
                    StringComparison.OrdinalIgnoreCase))
                {
                    return ResolveViaOEmbed(match.Groups[2].Value, report);
                }
                throw;
            }
        }

        /// <summary>
        /// Spotify в некоторых странах отдаёт «недоступно» (451). oEmbed
        /// обычно работает и без VPN — берём оттуда название трека.
        /// </summary>
        private static SpotifySelection ResolveViaOEmbed(string id, Action<int, string> report)
        {
            report(-1, "Spotify ограничил доступ, пробуем другой способ…");
            string target = "https://open.spotify.com/track/" + id;
            string api = "https://open.spotify.com/oembed?url=" + Uri.EscapeDataString(target);
            string json = FetchUtf8(api);
            JavaScriptSerializer serializer = new JavaScriptSerializer();
            Dictionary<string, object> root =
                serializer.DeserializeObject(json) as Dictionary<string, object>;
            string title = root != null ? Str(Get(root, "title")).Trim() : "";
            if (title.Length == 0)
            {
                throw new ConversionException("Не удалось прочитать ссылку Spotify.");
            }

            MediaTrack track = new MediaTrack();
            track.Title = title;
            SpotifySelection selection = new SpotifySelection();
            selection.Tracks.Add(track);
            return selection;
        }

        /// <summary>Добавляет https:// и приводит spotify.com к open.spotify.com.</summary>
        private static string NormalizeUrl(string url)
        {
            string value = (url ?? "").Trim();
            if (value.Length == 0) return value;
            if (value.StartsWith("spotify:", StringComparison.OrdinalIgnoreCase)) return value;
            if (value.StartsWith("//", StringComparison.Ordinal)) value = "https:" + value;
            else if (!Regex.IsMatch(value, @"^[a-z][a-z0-9+.-]*://", RegexOptions.IgnoreCase))
            {
                value = "https://" + value.TrimStart('/');
            }
            value = Regex.Replace(value, @"^(https?://)(www\.)?spotify\.com/",
                "$1open.spotify.com/", RegexOptions.IgnoreCase);
            return value;
        }

        internal static List<MediaTrack> ParseHtml(string html)
        {
            return ParseSelection(html).Tracks;
        }

        internal static SpotifySelection ParseSelection(string html)
        {
            Dictionary<string, object> entity = FindEntity(html);
            if (entity == null)
            {
                throw new ConversionException("Не удалось прочитать ссылку Spotify.");
            }

            SpotifySelection selection = new SpotifySelection();
            List<MediaTrack> tracks = selection.Tracks;
            HashSet<string> seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

            object[] list = Get(entity, "trackList") as object[];
            string type = Str(Get(entity, "type")).Trim();
            bool collection =
                string.Equals(type, "playlist", StringComparison.OrdinalIgnoreCase) ||
                string.Equals(type, "album", StringComparison.OrdinalIgnoreCase) ||
                (type.Length == 0 && list != null && list.Length > 1);

            if (collection)
            {
                // Для альбома или плейлиста все файлы складываем в отдельную
                // папку с названием подборки.
                selection.CollectionName = Str(Get(entity, "name")).Trim();
                if (selection.CollectionName.Length == 0) selection.CollectionName = "Плейлист Spotify";
            }

            if (list != null && list.Length > 0)
            {
                for (int i = 0; i < list.Length; i++)
                {
                    Dictionary<string, object> item = list[i] as Dictionary<string, object>;
                    if (item == null) continue;
                    if (!Playable(item)) continue;
                    AddTrack(tracks, seen,
                        Str(Get(item, "title")),
                        Str(Get(item, "subtitle")),
                        Int(Get(item, "duration")));
                }
            }
            else
            {
                if (!Playable(entity))
                {
                    throw new ConversionException("Этот трек Spotify недоступен для прослушивания.");
                }
                AddTrack(tracks, seen,
                    Str(Get(entity, "name")),
                    JoinArtists(entity),
                    Int(Get(entity, "duration")));
            }

            if (tracks.Count == 0)
            {
                throw new ConversionException("В ссылке Spotify не нашлось доступных треков.");
            }
            return selection;
        }

        private static bool Playable(Dictionary<string, object> item)
        {
            object value = Get(item, "isPlayable");
            return !(value is bool) || (bool)value;
        }

        private static void AddTrack(List<MediaTrack> tracks, HashSet<string> seen,
            string title, string artist, int duration)
        {
            title = (title ?? "").Trim();
            artist = (artist ?? "").Trim();
            if (title.Length == 0) return;
            string key = (artist + "|" + title).ToLowerInvariant();
            if (!seen.Add(key)) return;

            MediaTrack track = new MediaTrack();
            track.Title = title;
            track.Artist = artist;
            track.DurationMs = duration;
            tracks.Add(track);
        }

        private static string JoinArtists(Dictionary<string, object> entity)
        {
            object[] artists = Get(entity, "artists") as object[];
            if (artists == null || artists.Length == 0) return "";
            List<string> names = new List<string>();
            for (int i = 0; i < artists.Length; i++)
            {
                Dictionary<string, object> artist = artists[i] as Dictionary<string, object>;
                if (artist == null) continue;
                string name = Str(Get(artist, "name")).Trim();
                if (name.Length > 0) names.Add(name);
            }
            return string.Join(", ", names.ToArray());
        }

        private static string BuildEmbedUrl(string url)
        {
            url = NormalizeUrl(url);
            Match match = WebLink.Match(url ?? "");
            if (match.Success)
            {
                return "https://open.spotify.com/embed/" + match.Groups[1].Value + "/" + match.Groups[2].Value;
            }

            match = UriLink.Match(url ?? "");
            if (match.Success)
            {
                return "https://open.spotify.com/embed/" + match.Groups[1].Value + "/" + match.Groups[2].Value;
            }

            string final = FollowRedirect(url);
            final = NormalizeUrl(final);
            match = WebLink.Match(final ?? "");
            if (match.Success)
            {
                return "https://open.spotify.com/embed/" + match.Groups[1].Value + "/" + match.Groups[2].Value;
            }

            throw new ConversionException("Это не похоже на ссылку Spotify (трек, альбом или плейлист).");
        }

        private static string FollowRedirect(string url)
        {
            try
            {
                HttpWebRequest request = (HttpWebRequest)WebRequest.Create(url);
                request.AllowAutoRedirect = true;
                request.Method = "GET";
                request.Timeout = 20000;
                request.UserAgent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";
                using (HttpWebResponse response = (HttpWebResponse)request.GetResponse())
                {
                    return response.ResponseUri != null ? response.ResponseUri.ToString() : url;
                }
            }
            catch
            {
                return url;
            }
        }

        private static string FetchUtf8(string url)
        {
            try
            {
                HttpWebRequest request = (HttpWebRequest)WebRequest.Create(url);
                request.Method = "GET";
                request.Timeout = 20000;
                request.ReadWriteTimeout = 20000;
                request.UserAgent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";
                request.Accept = "application/json";
                using (HttpWebResponse response = (HttpWebResponse)request.GetResponse())
                using (Stream stream = response.GetResponseStream())
                using (MemoryStream memory = new MemoryStream())
                {
                    stream.CopyTo(memory);
                    return Encoding.UTF8.GetString(memory.ToArray());
                }
            }
            catch (Exception ex)
            {
                throw new ConversionException("Не удалось открыть ссылку Spotify: " + ex.Message);
            }
        }

        private static string Fetch(string url)
        {
            try
            {
                HttpWebRequest request = (HttpWebRequest)WebRequest.Create(url);
                request.Method = "GET";
                request.Timeout = 20000;
                request.ReadWriteTimeout = 20000;
                request.UserAgent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";
                request.Accept = "text/html,application/xhtml+xml";
                using (HttpWebResponse response = (HttpWebResponse)request.GetResponse())
                using (Stream stream = response.GetResponseStream())
                using (StreamReader reader = new StreamReader(stream, Encoding.UTF8))
                {
                    return reader.ReadToEnd();
                }
            }
            catch (Exception ex)
            {
                throw new ConversionException("Не удалось открыть ссылку Spotify: " + ex.Message);
            }
        }

        private static Dictionary<string, object> FindEntity(string html)
        {
            int marker = html.IndexOf("id=\"__NEXT_DATA__\"", StringComparison.Ordinal);
            if (marker < 0) return null;
            int start = html.IndexOf('>', marker);
            if (start < 0) return null;
            start++;
            int end = html.IndexOf("</script>", start, StringComparison.Ordinal);
            if (end < 0) return null;

            string json = html.Substring(start, end - start);
            try
            {
                JavaScriptSerializer serializer = new JavaScriptSerializer();
                serializer.MaxJsonLength = 8 * 1024 * 1024;
                object root = serializer.DeserializeObject(json);
                object state = Dig(root, "props", "pageProps", "state");
                object data = Dig(state, "data");
                return Dig(data, "entity") as Dictionary<string, object>;
            }
            catch
            {
                return null;
            }
        }

        private static object Dig(object root, params string[] path)
        {
            object current = root;
            for (int i = 0; i < path.Length; i++)
            {
                Dictionary<string, object> map = current as Dictionary<string, object>;
                if (map == null) return null;
                object next;
                if (!map.TryGetValue(path[i], out next)) return null;
                current = next;
            }
            return current;
        }

        private static object Get(Dictionary<string, object> map, string key)
        {
            if (map == null) return null;
            object value;
            return map.TryGetValue(key, out value) ? value : null;
        }

        private static string Str(object value)
        {
            return value == null ? "" : Convert.ToString(value, CultureInfo.InvariantCulture);
        }

        private static int Int(object value)
        {
            if (value == null) return 0;
            try { return Convert.ToInt32(value, CultureInfo.InvariantCulture); }
            catch { return 0; }
        }
    }

    /// <summary>
    /// Яндекс Музыка: публичный API отдаёт метаданные трека/альбома/плейлиста
    /// без авторизации. Сам трек ищем на YouTube — как со Spotify, потому что
    /// прямая ссылка на MP3 требует токен пользователя.
    /// </summary>
    internal static class YandexLinks
    {
        private static readonly Regex TrackLink = new Regex(
            @"music\.yandex\.(?:ru|com|kz|by|ua)/(?:intl-[a-z-]+/)?album/(\d+)/track/(\d+)",
            RegexOptions.IgnoreCase);
        private static readonly Regex AlbumLink = new Regex(
            @"music\.yandex\.(?:ru|com|kz|by|ua)/(?:intl-[a-z-]+/)?album/(\d+)(?:[/?#]|$)",
            RegexOptions.IgnoreCase);
        private static readonly Regex PlaylistLink = new Regex(
            @"music\.yandex\.(?:ru|com|kz|by|ua)/(?:intl-[a-z-]+/)?users/([^/]+)/playlists/(\d+)",
            RegexOptions.IgnoreCase);

        static YandexLinks()
        {
            try
            {
                ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
            }
            catch { }
        }

        public static bool LooksLike(string url)
        {
            return !string.IsNullOrEmpty(url) &&
                url.IndexOf("music.yandex.", StringComparison.OrdinalIgnoreCase) >= 0;
        }

        public static SpotifySelection ResolveSelection(string url, Action<int, string> report)
        {
            report(-1, "Получаем данные Яндекс Музыки…");
            SpotifySelection selection = new SpotifySelection();
            HashSet<string> seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

            Match track = TrackLink.Match(url);
            if (track.Success)
            {
                Dictionary<string, object> root = Fetch(
                    "https://api.music.yandex.net/tracks/" + track.Groups[2].Value);
                object[] list = Get(root, "result") as object[];
                Dictionary<string, object> item = list != null && list.Length > 0
                    ? list[0] as Dictionary<string, object> : null;
                AddTrack(selection.Tracks, seen, item, "");
                if (selection.Tracks.Count == 0)
                    throw new ConversionException("Не удалось прочитать трек Яндекс Музыки.");
                return selection;
            }

            Match playlist = PlaylistLink.Match(url);
            if (playlist.Success)
            {
                string api = "https://api.music.yandex.net/users/" +
                    Uri.EscapeDataString(playlist.Groups[1].Value) +
                    "/playlists/" + playlist.Groups[2].Value;
                Dictionary<string, object> root = Fetch(api);
                Dictionary<string, object> result = Get(root, "result") as Dictionary<string, object>;
                if (result == null)
                    throw new ConversionException("Не удалось прочитать плейлист Яндекс Музыки.");
                selection.CollectionName = Str(Get(result, "title")).Trim();
                object[] tracks = Get(result, "tracks") as object[];
                if (tracks != null)
                {
                    for (int i = 0; i < tracks.Length; i++)
                    {
                        Dictionary<string, object> item = tracks[i] as Dictionary<string, object>;
                        AddTrack(selection.Tracks, seen, item, "");
                    }
                }
                if (selection.Tracks.Count == 0)
                    throw new ConversionException("В плейлисте Яндекс Музыки не нашлось треков.");
                if (selection.CollectionName.Length == 0)
                    selection.CollectionName = "Плейлист Яндекс Музыки";
                return selection;
            }

            Match album = AlbumLink.Match(url);
            if (album.Success)
            {
                Dictionary<string, object> root = Fetch(
                    "https://api.music.yandex.net/albums/" + album.Groups[1].Value + "/with-tracks");
                Dictionary<string, object> result = Get(root, "result") as Dictionary<string, object>;
                if (result == null)
                    throw new ConversionException("Не удалось прочитать альбом Яндекс Музыки.");
                selection.CollectionName = Str(Get(result, "title")).Trim();
                string albumArtist = JoinArtists(result);
                object[] volumes = Get(result, "volumes") as object[];
                if (volumes != null)
                {
                    for (int v = 0; v < volumes.Length; v++)
                    {
                        object[] tracks = volumes[v] as object[];
                        if (tracks == null) continue;
                        for (int i = 0; i < tracks.Length; i++)
                        {
                            Dictionary<string, object> item = tracks[i] as Dictionary<string, object>;
                            AddTrack(selection.Tracks, seen, item, albumArtist);
                        }
                    }
                }
                if (selection.Tracks.Count == 0)
                    throw new ConversionException("В альбоме Яндекс Музыки не нашлось треков.");
                if (selection.CollectionName.Length == 0)
                    selection.CollectionName = "Альбом Яндекс Музыки";
                return selection;
            }

            throw new ConversionException(
                "Это не похоже на ссылку Яндекс Музыки (трек, альбом или плейлист).");
        }

        private static void AddTrack(List<MediaTrack> tracks, HashSet<string> seen,
            Dictionary<string, object> item, string fallbackArtist)
        {
            if (item == null) return;
            string title = Str(Get(item, "title")).Trim();
            string artist = JoinArtists(item);
            if (artist.Length == 0) artist = fallbackArtist;
            if (title.Length == 0) return;
            string key = (artist + "|" + title).ToLowerInvariant();
            if (!seen.Add(key)) return;

            MediaTrack track = new MediaTrack();
            track.Title = title;
            track.Artist = artist;
            track.DurationMs = Int(Get(item, "durationMs"));
            tracks.Add(track);
        }

        private static string JoinArtists(Dictionary<string, object> item)
        {
            object[] artists = Get(item, "artists") as object[];
            if (artists == null || artists.Length == 0) return "";
            List<string> names = new List<string>();
            for (int i = 0; i < artists.Length; i++)
            {
                Dictionary<string, object> artist = artists[i] as Dictionary<string, object>;
                if (artist == null) continue;
                string name = Str(Get(artist, "name")).Trim();
                if (name.Length > 0) names.Add(name);
            }
            return string.Join(", ", names.ToArray());
        }

        private static Dictionary<string, object> Fetch(string url)
        {
            HttpWebRequest request = (HttpWebRequest)WebRequest.Create(url);
            request.Method = "GET";
            request.Timeout = 20000;
            request.ReadWriteTimeout = 20000;
            request.UserAgent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";
            request.Accept = "application/json";
            try
            {
                using (HttpWebResponse response = (HttpWebResponse)request.GetResponse())
                using (StreamReader reader = new StreamReader(
                    response.GetResponseStream(), Encoding.UTF8))
                {
                    JavaScriptSerializer serializer = new JavaScriptSerializer();
                    serializer.MaxJsonLength = 16 * 1024 * 1024;
                    return serializer.DeserializeObject(reader.ReadToEnd())
                        as Dictionary<string, object>;
                }
            }
            catch (Exception ex)
            {
                throw new ConversionException(
                    "Не удалось открыть Яндекс Музыку: " + ex.Message);
            }
        }

        private static object Get(Dictionary<string, object> map, string key)
        {
            if (map == null) return null;
            object value;
            return map.TryGetValue(key, out value) ? value : null;
        }

        private static string Str(object value)
        {
            return value == null ? "" : Convert.ToString(value, CultureInfo.InvariantCulture);
        }

        private static int Int(object value)
        {
            if (value == null) return 0;
            try { return Convert.ToInt32(value, CultureInfo.InvariantCulture); }
            catch { return 0; }
        }
    }

    internal sealed class MediaDownloader
    {        private static readonly Regex Progress = new Regex(
            @"^\[download\]\s+([0-9]+(?:\.[0-9]+)?)%", RegexOptions.Compiled);

        private readonly object gate = new object();
        private readonly List<string> files = new List<string>();
        private Process active;
        private volatile bool cancelled;
        private string lastFolder = "";

        /// <summary>Папка, куда реально легли файлы (для плейлиста — подпапка).</summary>
        public string LastFolder
        {
            get { lock (gate) { return lastFolder; } }
        }

        public void Cancel()
        {
            cancelled = true;
            Process process;
            lock (gate) { process = active; }
            if (process == null) return;
            try
            {
                ProcessStartInfo kill = new ProcessStartInfo(
                    "taskkill", "/PID " + process.Id + " /T /F");
                kill.CreateNoWindow = true;
                kill.UseShellExecute = false;
                Process.Start(kill);
            }
            catch
            {
                try { process.Kill(); } catch { }
            }
        }

        public List<string> Download(string url, bool spotify, bool audio, string audioFormat,
            string folder, string quality, Action<int, string> report)
        {
            cancelled = false;
            lock (gate)
            {
                files.Clear();
                lastFolder = folder;
            }

            report(-1, "Готовим загрузчик…");
            YtDlpBundle.Ensure();
            Directory.CreateDirectory(folder);

            List<MediaTrack> tracks;
            string collectionName = "";
            bool yandex = YandexLinks.LooksLike(url);
            if (yandex)
            {
                audio = true;
                if (string.IsNullOrEmpty(audioFormat)) audioFormat = "mp3";
            }
            bool music = spotify || yandex;
            if (music)
            {
                SpotifySelection selection = spotify
                    ? SpotifyLinks.ResolveSelection(url, report)
                    : YandexLinks.ResolveSelection(url, report);
                tracks = selection.Tracks;
                collectionName = selection.CollectionName;
            }
            else
            {
                tracks = new List<MediaTrack>();
                MediaTrack single = new MediaTrack();
                single.Title = audio ? "Музыка" : "Видео";
                tracks.Add(single);

                // Плейлист отличается от обычного видео: yt-dlp отдаёт для
                // него название подборки. Тогда создаём отдельную папку.
                collectionName = ProbePlaylistTitle(url);
            }

            string targetFolder = folder;
            if (!string.IsNullOrEmpty(collectionName) && !(music && tracks.Count == 1))
            {
                targetFolder = MakeCollectionFolder(folder, collectionName);
                Directory.CreateDirectory(targetFolder);
                lock (gate) { lastFolder = targetFolder; }

                string name = Path.GetFileName(targetFolder);
                report(-1, "Плейлист: " + name);
            }

            int total = tracks.Count;
            int failed = 0;
            string lastError = null;
            for (int i = 0; i < total; i++)
            {
                if (cancelled) throw new ConversionCancelledException();

                MediaTrack track = tracks[i];
                string target;
                if (music)
                {
                    report(-1, total > 1
                        ? "Ищем на YouTube " + (i + 1) + " из " + total + " · " + track.Title
                        : "Ищем на YouTube: " + track.Title);
                    target = FindTarget(track);
                    if (cancelled) throw new ConversionCancelledException();
                }
                else
                {
                    target = url;
                }

                int index = i;
                string stage;
                if (music)
                {
                    stage = total > 1
                        ? "Скачиваем " + (i + 1) + " из " + total + " · " + track.Title
                        : "Скачиваем · " + track.Title;
                }
                else
                {
                    stage = audio ? "Скачиваем музыку…" : "Скачиваем видео…";
                }

                try
                {
                    RunOne(target, audio, audioFormat, targetFolder, quality, delegate(int percent)
                    {
                        int overall = total > 1
                            ? (int)Math.Round((index + percent / 100.0) * 100.0 / total)
                            : percent;
                        report(overall, stage);
                    });
                }
                catch (ConversionCancelledException)
                {
                    throw;
                }
                catch (ConversionException ex)
                {
                    if (!music) throw;
                    failed++;
                    lastError = ex.Message;
                    report(total > 1 ? (int)Math.Round((index + 1) * 100.0 / total) : 100,
                        "Пропущено: " + track.Title);
                }
            }

            lock (gate)
            {
                if (files.Count == 0)
                {
                    throw new ConversionException(lastError != null
                        ? lastError
                        : "Ничего не скачалось.");
                }
                if (failed > 0 && music)
                {
                    report(100, "Готово, пропущено треков: " + failed);
                }
                return new List<string>(files);
            }
        }

        private static bool IsYouTubeTarget(string target)
        {
            if (string.IsNullOrEmpty(target)) return false;
            string value = target.ToLowerInvariant();
            return value.StartsWith("ytsearch") ||
                value.IndexOf("youtube.com", StringComparison.Ordinal) >= 0 ||
                value.IndexOf("youtu.be", StringComparison.Ordinal) >= 0;
        }

        private sealed class SearchHit
        {
            public string Id = "";
            public string Title = "";
            public string Uploader = "";
            public double Duration;
            public double Score;
        }

        private static readonly Regex WordRegex = new Regex(
            @"[\p{L}\p{Nd}]+", RegexOptions.Compiled);

        private static readonly HashSet<string> MatchStopWords =
            new HashSet<string>(StringComparer.OrdinalIgnoreCase)
            {
                "official", "audio", "video", "music", "lyrics", "lyric",
                "topic", "feat", "ft", "prod", "remaster", "remastered",
                "version", "the", "a", "an", "and", "и", "в", "на", "с",
                "из", "по", "для", "new", "full", "hq", "hd"
            };

        private string FindTarget(MediaTrack track)
        {
            string title = (track.Title ?? "").Trim();
            if (title.Length == 0) title = track.Query;
            if (string.IsNullOrWhiteSpace(title))
                throw new ConversionException("Пустое название трека.");

            List<string> queries = new List<string>();
            if (!string.IsNullOrWhiteSpace(track.Query)) queries.Add(track.Query.Trim());
            queries.Add(title);
            queries.Add(title + " official audio");

            Dictionary<string, SearchHit> pool = new Dictionary<string, SearchHit>();
            for (int q = 0; q < queries.Count; q++)
            {
                List<SearchHit> found = SearchCandidates(queries[q], 10);
                for (int i = 0; i < found.Count; i++)
                    if (!pool.ContainsKey(found[i].Id)) pool[found[i].Id] = found[i];
                if (cancelled) throw new ConversionCancelledException();

                SearchHit early = BestHit(track, pool.Values);
                if (early != null && early.Score >= 0.8) return "https://www.youtube.com/watch?v=" + early.Id;
            }

            SearchHit best = BestHit(track, pool.Values);
            if (best == null || best.Score < 0.5)
            {
                throw new ConversionException(
                    "Не нашлось точного совпадения на YouTube: " + track.Query);
            }
            return "https://www.youtube.com/watch?v=" + best.Id;
        }

        private static SearchHit BestHit(MediaTrack track, IEnumerable<SearchHit> hits)
        {
            SearchHit best = null;
            foreach (SearchHit hit in hits)
            {
                hit.Score = MatchScore(track, hit);
                if (best == null || hit.Score > best.Score) best = hit;
            }
            return best;
        }

        private List<SearchHit> SearchCandidates(string query, int count)
        {
            List<SearchHit> hits = new List<SearchHit>();
            StringBuilder args = new StringBuilder();
            Add(args, "--ignore-config");
            Add(args, "--no-warnings");
            Add(args, "--color", "never");
            Add(args, "--simulate");
            Add(args, "--flat-playlist");
            Add(args, "--no-playlist");
            Add(args, "--print", "%(id)s\t%(title)s\t%(duration)s\t%(uploader)s");
            Add(args, "ytsearch" + Math.Max(1, count) + ":" + query);

            ProcessStartInfo psi = new ProcessStartInfo(YtDlpBundle.Path, args.ToString());
            psi.UseShellExecute = false;
            psi.CreateNoWindow = true;
            psi.RedirectStandardOutput = true;
            psi.RedirectStandardError = true;
            psi.StandardOutputEncoding = Encoding.UTF8;
            psi.StandardErrorEncoding = Encoding.UTF8;

            StringBuilder output = new StringBuilder();
            using (Process process = new Process())
            {
                process.StartInfo = psi;
                process.OutputDataReceived += delegate(object sender, DataReceivedEventArgs e)
                {
                    if (e.Data != null) output.AppendLine(e.Data.Trim());
                };
                process.ErrorDataReceived += delegate(object sender, DataReceivedEventArgs e) { };
                lock (gate) { active = process; }
                try
                {
                    process.Start();
                    process.BeginOutputReadLine();
                    process.BeginErrorReadLine();
                    process.WaitForExit();
                }
                catch
                {
                    return hits;
                }
                finally
                {
                    lock (gate) { active = null; }
                }
            }

            if (cancelled) return hits;
            string[] lines = output.ToString().Split(new char[] { '\r', '\n' },
                StringSplitOptions.RemoveEmptyEntries);
            for (int i = 0; i < lines.Length && hits.Count < count; i++)
            {
                string[] parts = lines[i].Split('\t');
                if (parts.Length < 2 || parts[0].Length == 0) continue;
                SearchHit hit = new SearchHit();
                hit.Id = parts[0].Trim();
                hit.Title = parts[1].Trim();
                if (parts.Length > 2)
                {
                    double duration;
                    if (double.TryParse(parts[2], NumberStyles.Float,
                        CultureInfo.InvariantCulture, out duration))
                        hit.Duration = duration;
                }
                if (parts.Length > 3) hit.Uploader = parts[3].Trim();
                if (hit.Id.Length > 0 && hit.Title.Length > 0) hits.Add(hit);
            }
            return hits;
        }

        private static double MatchScore(MediaTrack track, SearchHit hit)
        {
            string wanted = NormalizeMatch(track.Title);
            if (wanted.Length == 0) return -100;
            string title = NormalizeMatch(hit.Title);
            string uploader = NormalizeMatch(hit.Uploader);
            HashSet<string> wantedWords = MatchWords(wanted);

            int matched = 0;
            foreach (string word in wantedWords)
                if (MatchWords(title).Contains(word) || MatchWords(uploader).Contains(word))
                    matched++;
            double titleScore = wantedWords.Count == 0 ? 0
                : (double)matched / wantedWords.Count;
            if (title.Contains(wanted) || wanted.Contains(title)) titleScore = 1.0;
            // Название должно совпадать: одного исполнителя и длительности мало,
            // иначе вместо трека скачивается другая песня.
            if (titleScore < 0.5) return -5;

            double artistScore = 0;
            string artist = NormalizeMatch(track.Artist);
            if (artist.Length > 0)
            {
                HashSet<string> artistWords = MatchWords(artist);
                int artistMatched = 0;
                foreach (string word in artistWords)
                    if (MatchWords(title).Contains(word) || MatchWords(uploader).Contains(word))
                        artistMatched++;
                if (artistWords.Count > 0)
                    artistScore = (double)artistMatched / artistWords.Count;
            }

            double durationScore = 0;
            if (track.DurationMs > 0 && hit.Duration > 0)
            {
                double diff = Math.Abs(hit.Duration - track.DurationMs / 1000.0);
                if (diff <= 2) durationScore = 0.35;
                else if (diff <= 6) durationScore = 0.25;
                else if (diff <= 12) durationScore = 0.10;
                else if (diff <= 25) durationScore = -0.15;
                else durationScore = -0.55;
            }

            double score = titleScore * 0.58 + artistScore * 0.24 + durationScore;
            string[] bad = { "cover", "remix", "nightcore", "8d", "sped up",
                "slowed", "instrumental", "karaoke", "reaction", "live",
                "concert", "tutorial", "shorts", "meme", "прикол", "кавер" };
            for (int i = 0; i < bad.Length; i++)
            {
                if (title.Contains(bad[i]) && !wanted.Contains(bad[i]))
                {
                    score -= 0.30;
                    break;
                }
            }
            if (uploader.Contains("topic") || uploader.Contains("official"))
                score += 0.06;
            return score;
        }

        private static string NormalizeMatch(string value)
        {
            if (string.IsNullOrEmpty(value)) return "";
            string lower = value.ToLowerInvariant().Replace('ё', 'е');
            MatchCollection matches = WordRegex.Matches(lower);
            StringBuilder text = new StringBuilder();
            for (int i = 0; i < matches.Count; i++)
            {
                if (text.Length > 0) text.Append(' ');
                text.Append(matches[i].Value);
            }
            return text.ToString();
        }

        private static HashSet<string> MatchWords(string value)
        {
            HashSet<string> words = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            string[] parts = value.Split(new char[] { ' ' }, StringSplitOptions.RemoveEmptyEntries);
            for (int i = 0; i < parts.Length; i++)
                if (!MatchStopWords.Contains(parts[i])) words.Add(parts[i]);
            return words;
        }

        private string FindId(string query, string matchFilter)
        {
            StringBuilder args = new StringBuilder();
            Add(args, "--ignore-config");
            Add(args, "--no-warnings");
            Add(args, "--color", "never");
            Add(args, "--simulate");
            Add(args, "--flat-playlist");
            Add(args, "--no-playlist");
            Add(args, "--print", "%(id)s");
            if (!string.IsNullOrEmpty(matchFilter))
            {
                Add(args, "--match-filter", matchFilter);
            }
            Add(args, "ytsearch5:" + query);

            ProcessStartInfo psi = new ProcessStartInfo(YtDlpBundle.Path, args.ToString());
            psi.UseShellExecute = false;
            psi.CreateNoWindow = true;
            psi.RedirectStandardOutput = true;
            psi.RedirectStandardError = true;
            psi.StandardOutputEncoding = Encoding.UTF8;
            psi.StandardErrorEncoding = Encoding.UTF8;

            StringBuilder output = new StringBuilder();
            using (Process process = new Process())
            {
                process.StartInfo = psi;
                process.OutputDataReceived += delegate(object sender, DataReceivedEventArgs e)
                {
                    if (e.Data != null) output.AppendLine(e.Data.Trim());
                };
                process.ErrorDataReceived += delegate(object sender, DataReceivedEventArgs e) { };

                lock (gate) { active = process; }
                try
                {
                    process.Start();
                    process.BeginOutputReadLine();
                    process.BeginErrorReadLine();
                    process.WaitForExit();
                }
                catch
                {
                    return null;
                }
                finally
                {
                    lock (gate) { active = null; }
                }
            }

            if (cancelled) return null;

            string[] lines = output.ToString().Split('\n');
            for (int i = 0; i < lines.Length; i++)
            {
                string line = lines[i].Trim();
                if (line.Length < 6 || line.Length > 32) continue;
                bool valid = true;
                for (int j = 0; j < line.Length; j++)
                {
                    char c = line[j];
                    if (!char.IsLetterOrDigit(c) && c != '-' && c != '_')
                    {
                        valid = false;
                        break;
                    }
                }
                if (valid) return line;
            }
            return null;
        }

        private string ProbePlaylistTitle(string url)
        {
            StringBuilder args = new StringBuilder();
            Add(args, "--ignore-config");
            Add(args, "--no-warnings");
            Add(args, "--color", "never");
            Add(args, "--simulate");
            Add(args, "--flat-playlist");
            Add(args, "--no-playlist");
            Add(args, "--playlist-end", "1");
            Add(args, "--print", "%(playlist_title)s");
            Add(args, url);

            ProcessStartInfo psi = new ProcessStartInfo(YtDlpBundle.Path, args.ToString());
            psi.UseShellExecute = false;
            psi.CreateNoWindow = true;
            psi.RedirectStandardOutput = true;
            psi.RedirectStandardError = true;
            psi.StandardOutputEncoding = Encoding.UTF8;
            psi.StandardErrorEncoding = Encoding.UTF8;

            StringBuilder output = new StringBuilder();
            using (Process process = new Process())
            {
                process.StartInfo = psi;
                process.OutputDataReceived += delegate(object sender, DataReceivedEventArgs e)
                {
                    if (e.Data != null) output.AppendLine(e.Data.Trim());
                };
                process.ErrorDataReceived += delegate(object sender, DataReceivedEventArgs e) { };

                lock (gate) { active = process; }
                try
                {
                    process.Start();
                    process.BeginOutputReadLine();
                    process.BeginErrorReadLine();
                    if (!process.WaitForExit(40000))
                    {
                        try { process.Kill(); } catch { }
                        return "";
                    }
                    process.WaitForExit();
                }
                catch
                {
                    return "";
                }
                finally
                {
                    lock (gate) { active = null; }
                }
            }

            if (cancelled) return "";

            string[] lines = output.ToString().Split('\n');
            for (int i = 0; i < lines.Length; i++)
            {
                string line = lines[i].Trim();
                if (line.Length == 0) continue;
                if (line == "NA" || line == "N/A" || line == "None") return "";
                return line;
            }
            return "";
        }

        internal static string MakeCollectionFolder(string parent, string name)
        {
            string baseName = SanitizeFolderName(name);
            string candidate = Path.Combine(parent, baseName);
            if (!Directory.Exists(candidate) || IsEmptyFolder(candidate)) return candidate;

            for (int i = 2; i < 1000; i++)
            {
                candidate = Path.Combine(parent, baseName + " (" + i.ToString(CultureInfo.InvariantCulture) + ")");
                if (!Directory.Exists(candidate) || IsEmptyFolder(candidate)) return candidate;
            }

            return Path.Combine(parent, baseName + " (" +
                Guid.NewGuid().ToString("N").Substring(0, 6) + ")");
        }

        internal static string SanitizeFolderName(string name)
        {
            string value = (name ?? "").Trim();
            char[] invalid = Path.GetInvalidFileNameChars();
            StringBuilder clean = new StringBuilder(value.Length);
            for (int i = 0; i < value.Length; i++)
            {
                char c = value[i];
                bool bad = false;
                for (int j = 0; j < invalid.Length; j++)
                {
                    if (c == invalid[j]) { bad = true; break; }
                }
                clean.Append(bad ? ' ' : c);
            }

            value = Regex.Replace(clean.ToString(), @"\s+", " ").Trim();
            value = value.Trim(' ', '.', '-');
            if (value.Length > 80) value = value.Substring(0, 80).TrimEnd(' ', '.', '-');
            if (value.Length > 0 && IsReservedName(value)) value = "_" + value;
            return value.Length > 0 ? value : "Плейлист";
        }

        private static bool IsReservedName(string name)
        {
            int dot = name.IndexOf('.');
            string bare = (dot >= 0 ? name.Substring(0, dot) : name).Trim().ToUpperInvariant();
            if (bare == "CON" || bare == "PRN" || bare == "AUX" || bare == "NUL") return true;
            if (bare.Length == 4 &&
                (bare.StartsWith("COM", StringComparison.Ordinal) ||
                 bare.StartsWith("LPT", StringComparison.Ordinal)) &&
                bare[3] >= '1' && bare[3] <= '9')
            {
                return true;
            }
            return false;
        }

        private static bool IsEmptyFolder(string path)
        {
            try { return Directory.GetFileSystemEntries(path).Length == 0; }
            catch { return false; }
        }

        internal static string DurationFilter(MediaTrack track)
        {
            if (track.DurationMs <= 0) return null;
            int seconds = track.DurationMs / 1000;
            if (seconds < 20) return null;

            // YouTube-версии трека обычно отличаются на несколько секунд,
            // поэтому допускаем небольшой запас, но отсекаем клипы и миксы.
            int tolerance = seconds < 90 ? 6 : 10;
            int low = Math.Max(0, seconds - tolerance);
            int high = seconds + tolerance;
            return "duration >= " + low.ToString(CultureInfo.InvariantCulture)
                + " & duration <= " + high.ToString(CultureInfo.InvariantCulture);
        }

        private const string BestVideoFormat = "bv*[ext=mp4]+ba[ext=m4a]/bv*+ba/b";
        private const string CombinedVideoFormat = "b[ext=mp4]/b/bv*+ba/b";

        private static string QualityVideoFormat(string quality)
        {
            int height;
            if (string.IsNullOrEmpty(quality) || quality == "best" ||
                !int.TryParse(quality, out height) || height <= 0)
            {
                return BestVideoFormat;
            }
            return "bv*[height<=" + height + "][ext=mp4]+ba[ext=m4a]/" +
                   "bv*[height<=" + height + "]+ba/b[height<=" + height + "]";
        }

        private static string QualityCombinedFormat(string quality)
        {
            int height;
            if (string.IsNullOrEmpty(quality) || quality == "best" ||
                !int.TryParse(quality, out height) || height <= 0)
            {
                return CombinedVideoFormat;
            }
            return "b[height<=" + height + "][ext=mp4]/b[height<=" + height + "]/b";
        }

        private sealed class Attempt
        {
            public readonly string Format;
            public readonly string ExtractorArgs;
            public readonly string Browser;

            public Attempt(string format, string extractorArgs, string browser = null)
            {
                Format = format;
                ExtractorArgs = extractorArgs;
                Browser = browser;
            }
        }

        // Если YouTube требует вход, yt-dlp умеет взять cookies из браузера.
        private static readonly string[] CookieBrowsers =
        {
            "firefox", "chrome", "edge", "brave", "opera", "vivaldi"
        };

        private void RunOne(string target, bool audio, string audioFormat, string folder,
            string quality, Action<int> percent)
        {
            string ffmpegDir = Path.GetDirectoryName(FfmpegBundle.Path);
            string format = string.IsNullOrEmpty(audioFormat) ? "mp3" : audioFormat;
            string template = Path.Combine(folder, audio
                ? "%(title).200B [%(id)s] (audio).%(ext)s"
                : "%(title).200B [%(id)s].%(ext)s");
            string listFile = Path.Combine(Path.GetTempPath(),
                "flamingif-" + Guid.NewGuid().ToString("N") + ".txt");

            List<Attempt> attempts = new List<Attempt>();
            if (!IsYouTubeTarget(target))
            {
                // Яндекс Музыка, SoundCloud, VK и прочие сайты не требуют
                // перебора YouTube-клиентов и cookies — одного прохода хватит.
                attempts.Add(new Attempt(audio ? null : QualityCombinedFormat(quality), null));
            }
            else if (audio)
            {
                attempts.Add(new Attempt(null, null));
                attempts.Add(new Attempt(null, "youtube:player_client=tv_embedded"));
                // android_vr чаще всего проходит проверку «вы не робот».
                attempts.Add(new Attempt(null, "youtube:player_client=android_vr"));
                attempts.Add(new Attempt(null, "youtube:player_client=web_safari"));
                attempts.Add(new Attempt(null, "youtube:player_client=android"));
                foreach (string browser in CookieBrowsers)
                {
                    attempts.Add(new Attempt(null, "youtube:player_client=web", browser));
                }
            }
            else
            {
                // Сначала выбранное качество: видео и звук отдельными дорожками.
                string videoFormat = QualityVideoFormat(quality);
                attempts.Add(new Attempt(videoFormat, null));
                // Если первый клиент не отдал звук, пробуем другой —
                // с тем же ограничением качества.
                attempts.Add(new Attempt(videoFormat, "youtube:player_client=tv_embedded"));
                // android_vr обходит проверку «вы не робот», но может отдать
                // только готовый файл 360p — это лучше, чем ошибка.
                attempts.Add(new Attempt(videoFormat, "youtube:player_client=android_vr"));
                attempts.Add(new Attempt(videoFormat, "youtube:player_client=web_safari"));
                // Последний шанс без cookies: готовый файл со звуком.
                attempts.Add(new Attempt(QualityCombinedFormat(quality), "youtube:player_client=android_vr"));
                attempts.Add(new Attempt("18", "youtube:player_client=android_vr"));
                attempts.Add(new Attempt(QualityCombinedFormat(quality), "youtube:player_client=android"));
                // YouTube иногда просит войти. Пробуем cookies из браузеров.
                string combinedFormat = QualityCombinedFormat(quality);
                foreach (string browser in CookieBrowsers)
                {
                    attempts.Add(new Attempt(videoFormat, "youtube:player_client=web", browser));
                    attempts.Add(new Attempt(combinedFormat, "youtube:player_client=web", browser));
                }
            }

            string lastError = null;
            List<string> found = null;

            for (int i = 0; i < attempts.Count; i++)
            {
                if (cancelled) throw new ConversionCancelledException();

                HashSet<string> before = Snapshot(folder);
                DateTime attemptStart = DateTime.UtcNow;
                try { if (File.Exists(listFile)) File.Delete(listFile); } catch { }

                try
                {
                    found = RunAttempt(attempts[i], target, audio, format, folder,
                        template, ffmpegDir, listFile, percent);
                }
                catch (ConversionCancelledException)
                {
                    CleanupNew(folder, before, attemptStart);
                    throw;
                }
                catch (ConversionException ex)
                {
                    lastError = BetterError(lastError, ex.Message);
                    CleanupNew(folder, before, attemptStart);
                    found = null;
                    if (i + 1 < attempts.Count) continue;
                    throw new ConversionException(lastError);
                }

                if (found.Count == 0)
                {
                    string recent = FindRecentFile(folder, attemptStart, audio, format);
                    if (recent != null) found.Add(recent);
                }

                if (found.Count == 0)
                {
                    lastError = "Файл скачался, но программа не смогла определить его путь.";
                    CleanupNew(folder, before, attemptStart);
                    found = null;
                    if (i + 1 < attempts.Count) continue;
                    throw new ConversionException(lastError);
                }

                break;
            }

            try { if (File.Exists(listFile)) File.Delete(listFile); } catch { }

            if (found == null || found.Count == 0)
            {
                throw new ConversionException(lastError != null ? lastError : "Ничего не скачалось.");
            }

            lock (gate)
            {
                for (int i = 0; i < found.Count; i++)
                {
                    string path = found[i];
                    bool exists = files.Exists(delegate(string known)
                    {
                        return string.Equals(known, path, StringComparison.OrdinalIgnoreCase);
                    });
                    if (!exists) files.Add(path);
                }
            }
        }

        private static bool IsYouTubeProblem(string message)
        {
            if (string.IsNullOrEmpty(message)) return false;
            return message.IndexOf("Sign in to confirm", StringComparison.OrdinalIgnoreCase) >= 0 ||
                message.IndexOf("not a bot", StringComparison.OrdinalIgnoreCase) >= 0 ||
                message.IndexOf("video is unavailable", StringComparison.OrdinalIgnoreCase) >= 0 ||
                message.IndexOf("Private video", StringComparison.OrdinalIgnoreCase) >= 0 ||
                message.IndexOf("members-only", StringComparison.OrdinalIgnoreCase) >= 0 ||
                message.IndexOf("confirm your age", StringComparison.OrdinalIgnoreCase) >= 0;
        }

        private static string BetterError(string current, string next)
        {
            if (string.IsNullOrEmpty(current)) return next;
            if (IsYouTubeProblem(next) && !IsYouTubeProblem(current)) return next;
            return current;
        }

        private List<string> RunAttempt(Attempt attempt, string target, bool audio, string format,
            string folder, string template, string ffmpegDir, string listFile, Action<int> percent)
        {
            StringBuilder args = new StringBuilder();
            Add(args, "--ignore-config");
            Add(args, "--no-warnings");
            Add(args, "--color", "never");
            Add(args, "--newline");
            Add(args, "--no-playlist");
            Add(args, "--force-overwrites");
            // Нестабильные сети и googlevideo: меньше соединений, больше повторов.
            Add(args, "--force-ipv4");
            Add(args, "--socket-timeout", "30");
            Add(args, "--http-chunk-size", "1M");
            Add(args, "--concurrent-fragments", "1");
            Add(args, "--retries", "10");
            Add(args, "--fragment-retries", "10");
            Add(args, "--ffmpeg-location", ffmpegDir);
            if (!string.IsNullOrEmpty(attempt.ExtractorArgs))
            {
                Add(args, "--extractor-args", attempt.ExtractorArgs);
            }
            if (!string.IsNullOrEmpty(attempt.Browser))
            {
                Add(args, "--cookies-from-browser", attempt.Browser);
            }
            Add(args, "-o", template);
            Add(args, "--print-to-file", "after_move:filepath");
            Add(args, listFile);

            if (audio)
            {
                Add(args, "-x");
                Add(args, "--audio-format", format);
                if (string.Equals(format, "mp3", StringComparison.OrdinalIgnoreCase))
                {
                    Add(args, "--audio-quality", "0");
                }
            }
            else
            {
                Add(args, "-f", attempt.Format);
                Add(args, "--merge-output-format", "mp4");
            }
            Add(args, target);

            ProcessStartInfo psi = new ProcessStartInfo(YtDlpBundle.Path, args.ToString());
            psi.UseShellExecute = false;
            psi.CreateNoWindow = true;
            psi.RedirectStandardOutput = true;
            psi.RedirectStandardError = true;
            psi.StandardOutputEncoding = Encoding.UTF8;
            psi.StandardErrorEncoding = Encoding.UTF8;

            StringBuilder error = new StringBuilder();
            StringBuilder lastLine = new StringBuilder();
            bool collecting = false;

            using (Process process = new Process())
            {
                process.StartInfo = psi;
                process.OutputDataReceived += delegate(object sender, DataReceivedEventArgs e)
                {
                    if (e.Data == null) return;
                    string line = e.Data.Trim();
                    if (line.Length == 0) return;

                    Match match = Progress.Match(line);
                    if (match.Success)
                    {
                        double value;
                        if (double.TryParse(match.Groups[1].Value, NumberStyles.Float,
                            CultureInfo.InvariantCulture, out value))
                        {
                            percent((int)Math.Max(0, Math.Min(100, value)));
                        }
                    }
                };
                process.ErrorDataReceived += delegate(object sender, DataReceivedEventArgs e)
                {
                    if (e.Data == null) return;
                    string line = e.Data.Trim();
                    if (line.Length == 0) return;

                    if (line.StartsWith("ERROR:", StringComparison.OrdinalIgnoreCase))
                    {
                        error.Length = 0;
                        error.Append(line);
                        collecting = true;
                        return;
                    }

                    if (collecting)
                    {
                        if (line.StartsWith("[download]", StringComparison.OrdinalIgnoreCase) ||
                            line.StartsWith("[Merger]", StringComparison.OrdinalIgnoreCase))
                        {
                            return;
                        }
                        if (error.Length < 700) error.Append(' ').Append(line);
                        return;
                    }

                    lastLine.Length = 0;
                    lastLine.Append(line);
                };

                lock (gate) { active = process; }
                try
                {
                    process.Start();
                    process.BeginOutputReadLine();
                    process.BeginErrorReadLine();
                    process.WaitForExit();
                }
                finally
                {
                    lock (gate) { active = null; }
                }

                if (cancelled) throw new ConversionCancelledException();
                if (process.ExitCode != 0)
                {
                    string message = error.ToString().Trim();
                    if (message.Length <= 6 && lastLine.Length > 0)
                    {
                        message = lastLine.ToString();
                    }
                    if (message.Length <= 6)
                    {
                        message = "yt-dlp завершился с ошибкой (код " + process.ExitCode + ").";
                    }
                    throw new ConversionException(message);
                }
            }

            return ReadResultFile(listFile, folder);
        }

        private static HashSet<string> Snapshot(string folder)
        {
            HashSet<string> names = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            try
            {
                string[] entries = Directory.GetFiles(folder);
                for (int i = 0; i < entries.Length; i++)
                {
                    names.Add(Path.GetFileName(entries[i]));
                }
            }
            catch { }
            return names;
        }

        private static void CleanupNew(string folder, HashSet<string> before, DateTime since)
        {
            // Неудачная попытка могла оставить видео без звука или недокачанный
            // файл. Убираем только то, чего не было до попытки.
            try
            {
                string[] exts = new string[]
                {
                    ".mp4", ".m4a", ".webm", ".mkv", ".mov", ".opus",
                    ".mp3", ".wav", ".part", ".ytdl", ".temp"
                };
                string[] entries = Directory.GetFiles(folder);
                for (int i = 0; i < entries.Length; i++)
                {
                    string path = entries[i];
                    string name = Path.GetFileName(path);
                    if (before.Contains(name)) continue;

                    string ext = Path.GetExtension(path).ToLowerInvariant();
                    bool allowed = false;
                    for (int j = 0; j < exts.Length; j++)
                    {
                        if (ext == exts[j]) { allowed = true; break; }
                    }
                    if (!allowed) continue;
                    if (File.GetLastWriteTimeUtc(path) < since.AddSeconds(-2)) continue;

                    try { File.Delete(path); } catch { }
                }
            }
            catch { }
        }

        private static List<string> ReadResultFile(string path, string folder)
        {
            List<string> paths = new List<string>();
            try
            {
                if (!File.Exists(path)) return paths;
                string[] lines = File.ReadAllLines(path);
                for (int i = 0; i < lines.Length; i++)
                {
                    string line = lines[i].Trim();
                    if (line.Length == 0) continue;

                    string resolved = ResolvePath(line, folder);
                    if (resolved == null) continue;

                    bool exists = paths.Exists(delegate(string known)
                    {
                        return string.Equals(known, resolved, StringComparison.OrdinalIgnoreCase);
                    });
                    if (!exists) paths.Add(resolved);
                }
            }
            catch { }
            return paths;
        }

        internal static string ResolvePath(string printed, string folder)
        {
            if (File.Exists(printed)) return printed;

            // yt-dlp иногда печатает путь в коротком формате 8.3
            // (C:\Users\NAME~1\...), который может не открываться.
            // Берём только имя файла и ищем его в папке сохранения.
            string name;
            try { name = Path.GetFileName(printed); }
            catch { name = null; }
            if (string.IsNullOrEmpty(name)) return null;

            string direct = Path.Combine(folder, name);
            if (File.Exists(direct)) return direct;

            try
            {
                string[] matches = Directory.GetFiles(folder, name);
                for (int i = 0; i < matches.Length; i++)
                {
                    if (string.Equals(Path.GetFileName(matches[i]), name,
                        StringComparison.OrdinalIgnoreCase))
                    {
                        return matches[i];
                    }
                }
            }
            catch { }
            return null;
        }

        private static string FindRecentFile(string folder, DateTime startedUtc,
            bool audio, string format)
        {
            try
            {
                string[] allowed = audio
                    ? new string[] { "." + format, ".m4a", ".opus", ".webm" }
                    : new string[] { ".mp4", ".mkv", ".webm", ".mov" };

                DateTime threshold = startedUtc.AddSeconds(-5);
                string best = null;
                DateTime bestTime = DateTime.MinValue;

                string[] entries = Directory.GetFiles(folder);
                for (int i = 0; i < entries.Length; i++)
                {
                    string path = entries[i];
                    string ext = Path.GetExtension(path).ToLowerInvariant();
                    if (ext == ".part" || ext == ".ytdl" || ext == ".temp") continue;

                    bool ok = false;
                    for (int j = 0; j < allowed.Length; j++)
                    {
                        if (ext == allowed[j]) { ok = true; break; }
                    }
                    if (!ok) continue;

                    DateTime written = File.GetLastWriteTimeUtc(path);
                    if (written < threshold) continue;
                    if (best == null || written > bestTime)
                    {
                        best = path;
                        bestTime = written;
                    }
                }
                return best;
            }
            catch
            {
                return null;
            }
        }

        private static void Add(StringBuilder args, string value)
        {
            if (args.Length > 0) args.Append(' ');
            args.Append('"').Append((value ?? "").Replace("\"", "\\\"")).Append('"');
        }

        private static void Add(StringBuilder args, string name, string value)
        {
            Add(args, name);
            Add(args, value);
        }
    }
}
