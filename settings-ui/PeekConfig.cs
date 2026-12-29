using System.Runtime.InteropServices;
using Microsoft.Win32;

namespace WincPeek.Settings;

public sealed class PeekConfig
{
    public bool Enabled { get; set; } = true;
    public bool Explorer { get; set; } = true;
    public bool Desktop { get; set; } = true;
    public bool ShowTrayIcon { get; set; } = true;
    public bool AllFiles { get; set; } = false;
    public bool PreviewMarkdown { get; set; } = true;
    public bool PreviewCode { get; set; } = true;
    public bool PreviewText { get; set; } = true;
    public bool PreviewImages { get; set; } = true;
    public bool PreviewPdf { get; set; } = true;
    public bool PreviewOffice { get; set; } = true;
    public string CustomExtensions { get; set; } = string.Empty;

    private const string RunKeyPath = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string RunValueName = "WincPeek";
    private const string AppPathsKeyPath = @"Software\Microsoft\Windows\CurrentVersion\App Paths\winc-peek.exe";
    private const uint WM_APP = 0x8000;
    private const uint WM_APP_RELOAD_CONFIG = WM_APP + 4;
    private const uint WM_APP_QUIT_DAEMON = WM_APP + 5;

    public static string ConfigDir =>
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "WincPeek");

    public static string ConfigPath => Path.Combine(ConfigDir, "config.ini");

    public static string DaemonExePath
    {
        get
        {
            var baseDir = AppContext.BaseDirectory;
            var candidate = Path.Combine(baseDir, "winc-peek.exe");
            return File.Exists(candidate) ? candidate : "winc-peek.exe";
        }
    }

    public static string StartMenuShortcutPath =>
        Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
            @"Microsoft\Windows\Start Menu\Programs\Winc Peek.lnk");

    public static PeekConfig Load()
    {
        var cfg = new PeekConfig();
        if (!File.Exists(ConfigPath))
            return cfg;

        foreach (var rawLine in File.ReadAllLines(ConfigPath))
        {
            var line = rawLine.Trim();
            if (line.Length == 0 || line.StartsWith('#') || line.StartsWith(';'))
                continue;

            var eq = line.IndexOf('=');
            if (eq <= 0)
                continue;

            var key = line[..eq].Trim();
            var value = line[(eq + 1)..].Trim();
            switch (key)
            {
                case "enabled": cfg.Enabled = ParseBool(value, cfg.Enabled); break;
                case "explorer": cfg.Explorer = ParseBool(value, cfg.Explorer); break;
                case "desktop": cfg.Desktop = ParseBool(value, cfg.Desktop); break;
                case "show_tray_icon": cfg.ShowTrayIcon = ParseBool(value, cfg.ShowTrayIcon); break;
                case "all_files": cfg.AllFiles = ParseBool(value, cfg.AllFiles); break;
                case "preview_markdown": cfg.PreviewMarkdown = ParseBool(value, cfg.PreviewMarkdown); break;
                case "preview_code": cfg.PreviewCode = ParseBool(value, cfg.PreviewCode); break;
                case "preview_text": cfg.PreviewText = ParseBool(value, cfg.PreviewText); break;
                case "preview_images": cfg.PreviewImages = ParseBool(value, cfg.PreviewImages); break;
                case "preview_pdf": cfg.PreviewPdf = ParseBool(value, cfg.PreviewPdf); break;
                case "preview_office": cfg.PreviewOffice = ParseBool(value, cfg.PreviewOffice); break;
                case "custom_extensions": cfg.CustomExtensions = value; break;
            }
        }
        return cfg;
    }

    public void Save()
    {
        Directory.CreateDirectory(ConfigDir);
        static string B(bool v) => v ? "true" : "false";
        var content = string.Join('\n',
            "# Winc Peek configuration",
            $"enabled={B(Enabled)}",
            $"explorer={B(Explorer)}",
            $"desktop={B(Desktop)}",
            $"show_tray_icon={B(ShowTrayIcon)}",
            $"all_files={B(AllFiles)}",
            $"preview_markdown={B(PreviewMarkdown)}",
            $"preview_code={B(PreviewCode)}",
            $"preview_text={B(PreviewText)}",
            $"preview_images={B(PreviewImages)}",
            $"preview_pdf={B(PreviewPdf)}",
            $"preview_office={B(PreviewOffice)}",
            $"custom_extensions={CustomExtensions.Trim()}",
            string.Empty);
        File.WriteAllText(ConfigPath, content);
    }

    public static bool IsAutoStartEnabled()
    {
        using var key = Registry.CurrentUser.OpenSubKey(RunKeyPath, false);
        return key?.GetValue(RunValueName) is string s && s.Length > 0;
    }

    public static void SetAutoStart(bool enabled)
    {
        using var key = Registry.CurrentUser.CreateSubKey(RunKeyPath, true);
        if (enabled)
        {
            key.SetValue(RunValueName, $"\"{Path.GetFullPath(DaemonExePath)}\"", RegistryValueKind.String);
        }
        else
        {
            key.DeleteValue(RunValueName, false);
        }
    }

    public static bool IsRegistered() => File.Exists(StartMenuShortcutPath);

    public static void SetRegistered(bool enabled)
    {
        if (enabled)
        {
            var exe = Path.GetFullPath(DaemonExePath);
            var dir = Path.GetDirectoryName(exe) ?? string.Empty;
            var lnk = StartMenuShortcutPath;
            Directory.CreateDirectory(Path.GetDirectoryName(lnk)!);

            try
            {
                var shellType = Type.GetTypeFromProgID("WScript.Shell");
                if (shellType is not null)
                {
                    dynamic? shell = Activator.CreateInstance(shellType);
                    if (shell is not null)
                    {
                        dynamic shortcut = shell.CreateShortcut(lnk);
                        shortcut.TargetPath = exe;
                        shortcut.WorkingDirectory = dir;
                        shortcut.Description = "Winc Peek - Spacebar Quick Preview";
                        shortcut.IconLocation = $"{exe},0";
                        shortcut.Save();
                    }
                }
            }
            catch
            {
                // Best-effort shortcut creation
            }

            using var key = Registry.CurrentUser.CreateSubKey(AppPathsKeyPath, true);
            key.SetValue(string.Empty, exe, RegistryValueKind.String);
            key.SetValue("Path", dir, RegistryValueKind.String);
        }
        else
        {
            if (File.Exists(StartMenuShortcutPath))
                File.Delete(StartMenuShortcutPath);
            Registry.CurrentUser.DeleteSubKeyTree(AppPathsKeyPath, false);
        }
    }

    public static string WincConfigPath =>
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "winc", "config.json");

    public static string WincExePath
    {
        get
        {
            var baseDir = AppContext.BaseDirectory;
            var sibling = Path.Combine(baseDir, "winc.exe");
            if (File.Exists(sibling)) return sibling;
            var parent = Path.Combine(baseDir, "..", "winc.exe");
            if (File.Exists(parent)) return Path.GetFullPath(parent);
            return "winc.exe";
        }
    }

    public static (string Mode, string LightTheme, string DarkTheme) LoadWincThemes()
    {
        try
        {
            if (!File.Exists(WincConfigPath))
                return ("auto", "winc-day", "winc-night");
            var node = System.Text.Json.Nodes.JsonNode.Parse(File.ReadAllText(WincConfigPath));
            var mode = node?["theme"]?.GetValue<string>()?.ToLowerInvariant();
            if (mode is not ("light" or "dark" or "auto"))
                mode = "auto";
            var light = node?["lightTheme"]?.GetValue<string>();
            if (string.IsNullOrWhiteSpace(light))
                light = "winc-day";
            var dark = node?["darkTheme"]?.GetValue<string>();
            if (string.IsNullOrWhiteSpace(dark))
                dark = "winc-night";
            return (mode, light, dark);
        }
        catch
        {
            return ("auto", "winc-day", "winc-night");
        }
    }

    public static void SaveWincThemes(string mode, string lightTheme, string darkTheme)
    {
        try
        {
            var dir = Path.GetDirectoryName(WincConfigPath)!;
            Directory.CreateDirectory(dir);
            System.Text.Json.Nodes.JsonObject obj;
            if (File.Exists(WincConfigPath))
            {
                obj = System.Text.Json.Nodes.JsonNode.Parse(File.ReadAllText(WincConfigPath)) as System.Text.Json.Nodes.JsonObject
                      ?? new System.Text.Json.Nodes.JsonObject();
            }
            else
            {
                obj = new System.Text.Json.Nodes.JsonObject();
            }
            obj["theme"] = mode;
            obj["lightTheme"] = lightTheme;
            obj["darkTheme"] = darkTheme;
            var opts = new System.Text.Json.JsonSerializerOptions { WriteIndented = true };
            File.WriteAllText(WincConfigPath, obj.ToJsonString(opts));
        }
        catch
        {
            // Keep Peek settings save resilient if Winc config is locked or malformed.
        }
    }

    public static void NotifyDaemonReload()
    {
        var hwnd = FindWindowW("WincPeekMainWindow", null);
        if (hwnd != IntPtr.Zero)
            PostMessageW(hwnd, WM_APP_RELOAD_CONFIG, IntPtr.Zero, IntPtr.Zero);
    }

    public static void NotifyDaemonQuit()
    {
        var hwnd = FindWindowW("WincPeekMainWindow", null);
        if (hwnd != IntPtr.Zero)
            PostMessageW(hwnd, WM_APP_QUIT_DAEMON, IntPtr.Zero, IntPtr.Zero);
    }

    private static bool ParseBool(string value, bool fallback) => value.ToLowerInvariant() switch
    {
        "1" or "true" or "yes" or "on" => true,
        "0" or "false" or "no" or "off" => false,
        _ => fallback,
    };

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr FindWindowW(string lpClassName, string? lpWindowName);

    [DllImport("user32.dll")]
    private static extern bool PostMessageW(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
}
