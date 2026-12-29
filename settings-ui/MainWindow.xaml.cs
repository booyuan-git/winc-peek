using System.Diagnostics;
using System.Globalization;
using System.Text.Json.Nodes;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Graphics;
using WinRT.Interop;

namespace WincPeek.Settings;

public sealed partial class MainWindow : Window
{
    private readonly bool _isZh = CultureInfo.CurrentUICulture.TwoLetterISOLanguageName.Equals("zh", StringComparison.OrdinalIgnoreCase);
    private readonly List<(string Label, List<string> Items)> _formatGroups = new();

    public MainWindow()
    {
        InitializeComponent();

        ExtendsContentIntoTitleBar = true;
        SetTitleBar(AppTitleBar);

        ConfigureWindow();
        ApplyLocalization();
        LoadFormatsCatalog();
        RenderFormatGroups(string.Empty);
        LoadValues();
    }

    private void ConfigureWindow()
    {
        var hwnd = WindowNative.GetWindowHandle(this);
        var windowId = Microsoft.UI.Win32Interop.GetWindowIdFromWindow(hwnd);
        var appWindow = AppWindow.GetFromWindowId(windowId);

        appWindow.Title = _isZh ? "Winc Peek 设置" : "Winc Peek Settings";
        var iconPath = Path.Combine(AppContext.BaseDirectory, "Assets", "winc-peek.ico");
        if (File.Exists(iconPath))
        {
            appWindow.SetIcon(iconPath);
        }

        // Scale logical DIPs to physical pixels so the window stays spacious on HiDPI monitors (125%–200%).
        var dpi = GetDpiForWindow(hwnd);
        var scale = dpi > 0 ? dpi / 96.0 : 1.0;
        var area = DisplayArea.GetFromWindowId(windowId, DisplayAreaFallback.Primary).WorkArea;
        var targetW = (int)Math.Round(720 * scale);
        var targetH = (int)Math.Round(800 * scale);
        var size = new SizeInt32(
            Math.Min(targetW, Math.Max(480, area.Width - 40)),
            Math.Min(targetH, Math.Max(480, area.Height - 40)));
        appWindow.Resize(size);

        appWindow.Move(new PointInt32(
            area.X + Math.Max(0, (area.Width - size.Width) / 2),
            area.Y + Math.Max(0, (area.Height - size.Height) / 2)));
    }

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern uint GetDpiForWindow(IntPtr hwnd);

    private void ApplyLocalization()
    {
        if (!_isZh)
            return;

        TitleText.Text = "Winc Peek 设置";
        HeaderTitle.Text = "Winc Peek";
        HeaderSubtitle.Text = "基于 Winc 的轻量级空格快速预览工具";
        GeneralSectionTitle.Text = "常规";
        EnabledLabel.Text = "启用空格快速预览";
        EnabledDesc.Text = "选中文件按空格即可预览，不记录会话和最近历史";
        ExplorerLabel.Text = "在文件资源管理器中生效";
        DesktopLabel.Text = "在桌面中生效";
        TrayLabel.Text = "显示系统托盘图标";
        TrayDesc.Text = "关闭后可随时再次启动 Winc Peek 打开设置界面";
        AutoStartLabel.Text = "开机自动启动";
        AutoStartDesc.Text = "登录 Windows 后在后台静默运行";
        FileTypesSectionTitle.Text = "文件关联（允许预览的类型）";
        AllFilesLabel.Text = "预览全部文件";
        AllFilesDesc.Text = "忽略下方扩展名过滤，对所有文件响应空格预览";
        MarkdownCheck.Content = "Markdown (.md, .mdx, ...)";
        CodeCheck.Content = "代码与配置 (.c, .cpp, .js, .py, ...)";
        TextCheck.Content = "文本与数据 (.txt, .log, .csv, ...)";
        ImagesCheck.Content = "图片与 SVG (.png, .jpg, .svg, ...)";
        PdfCheck.Content = "PDF 文档 (.pdf)";
        OfficeCheck.Content = "Office / 电子书 (.docx, .xlsx, ...)";
        CustomExtLabel.Text = "自定义扩展名（逗号或空格分隔）";
        CustomExtBox.PlaceholderText = "例如：vue, svelte, zig";
        AllFormatsHeader.Text = "查看全部支持格式（130 种语言 / 309 扩展名 / 102 特殊文件名）";
        FormatSearchBox.PlaceholderText = "输入扩展名或文件名筛选，例如：zig, Dockerfile";
        WincSectionTitle.Text = "Winc 外观与预览";
        WincThemeLabel.Text = "外观模式";
        WincThemeDesc.Text = "独立配置，不影响已安装的 Winc";
        ThemeAutoItem.Content = "跟随系统";
        ThemeLightItem.Content = "浅色";
        ThemeDarkItem.Content = "深色";
        LightThemeLabel.Text = "浅色主题";
        DarkThemeLabel.Text = "深色主题";
        OpenWincLabel.Text = "字体与更多设置";
        OpenWincDesc.Text = "直接拉起内置 Winc 窗口，使用其原生设置修改字体和编辑器选项";
        OpenWincBtn.Content = "打开 Winc";
        OpenConfigBtn.Content = "打开配置目录";
        ExitBtn.Content = "退出程序";
        CancelBtn.Content = "取消";
        SaveBtn.Content = "保存并应用";
    }

    private static readonly (string Id, string Zh, string En)[] LightThemes =
    [
        ("winc-day", "Winc 晴昼", "Winc Daylight"),
        ("winc-paper", "Winc 宣纸", "Winc Rice Paper"),
        ("sky", "晴空", "Clear Sky"),
        ("paper", "素纸", "Plain Paper"),
        ("vermilion", "朱砂", "Vermilion"),
        ("mist", "晨雾", "Morning Mist"),
        ("veil-snow", "雪幕", "Snow Veil"),
        ("veil-linen", "纱幕", "Linen Veil"),
    ];

    private static readonly (string Id, string Zh, string En)[] DarkThemes =
    [
        ("winc-night", "Winc 夜航", "Winc Night Flight"),
        ("winc-slate", "Winc 远山", "Winc Distant Hills"),
        ("ink", "墨蓝", "Ink Blue"),
        ("ember", "炭火", "Ember"),
        ("midnight", "深夜", "Midnight"),
        ("dusk", "暮紫", "Dusk"),
        ("veil-night", "夜幕", "Night Veil"),
        ("veil-umber", "檀幕", "Umber Veil"),
    ];

    private void PopulateThemeCombos()
    {
        LightThemeCombo.Items.Clear();
        foreach (var (id, zh, en) in LightThemes)
            LightThemeCombo.Items.Add(new ComboBoxItem { Content = _isZh ? zh : en, Tag = id });

        DarkThemeCombo.Items.Clear();
        foreach (var (id, zh, en) in DarkThemes)
            DarkThemeCombo.Items.Add(new ComboBoxItem { Content = _isZh ? zh : en, Tag = id });
    }

    private static void SelectThemeById(ComboBox combo, string id)
    {
        for (var i = 0; i < combo.Items.Count; i++)
        {
            if (combo.Items[i] is ComboBoxItem item && string.Equals(item.Tag as string, id, StringComparison.OrdinalIgnoreCase))
            {
                combo.SelectedIndex = i;
                return;
            }
        }
        if (combo.Items.Count > 0)
            combo.SelectedIndex = 0;
    }

    private static string SelectedThemeId(ComboBox combo, string fallback) =>
        (combo.SelectedItem as ComboBoxItem)?.Tag as string ?? fallback;

    private void LoadValues()
    {
        PopulateThemeCombos();
        var cfg = PeekConfig.Load();
        EnabledToggle.IsOn = cfg.Enabled;
        ExplorerToggle.IsOn = cfg.Explorer;
        DesktopToggle.IsOn = cfg.Desktop;
        TrayToggle.IsOn = cfg.ShowTrayIcon;
        AutoStartToggle.IsOn = PeekConfig.IsAutoStartEnabled();
        AllFilesToggle.IsOn = cfg.AllFiles;
        MarkdownCheck.IsChecked = cfg.PreviewMarkdown;
        CodeCheck.IsChecked = cfg.PreviewCode;
        TextCheck.IsChecked = cfg.PreviewText;
        ImagesCheck.IsChecked = cfg.PreviewImages;
        PdfCheck.IsChecked = cfg.PreviewPdf;
        OfficeCheck.IsChecked = cfg.PreviewOffice;
        CustomExtBox.Text = cfg.CustomExtensions;
        var (mode, lightTheme, darkTheme) = PeekConfig.LoadWincThemes();
        WincThemeCombo.SelectedIndex = mode switch
        {
            "light" => 1,
            "dark" => 2,
            _ => 0,
        };
        SelectThemeById(LightThemeCombo, lightTheme);
        SelectThemeById(DarkThemeCombo, darkTheme);
        UpdateExtensionsCardState();
    }

    private void UpdateExtensionsCardState()
    {
        var enabled = !AllFilesToggle.IsOn;
        ExtensionsCard.Opacity = enabled ? 1.0 : 0.45;
        MarkdownCheck.IsEnabled = enabled;
        CodeCheck.IsEnabled = enabled;
        TextCheck.IsEnabled = enabled;
        ImagesCheck.IsEnabled = enabled;
        PdfCheck.IsEnabled = enabled;
        OfficeCheck.IsEnabled = enabled;
        CustomExtBox.IsEnabled = enabled;
    }

    private void AllFilesToggle_Toggled(object sender, RoutedEventArgs e)
    {
        UpdateExtensionsCardState();
    }

    private void FormatSearchBox_TextChanged(object sender, TextChangedEventArgs e)
    {
        RenderFormatGroups(FormatSearchBox.Text.Trim());
    }

    private void LoadFormatsCatalog()
    {
        _formatGroups.Clear();
        var path = Path.Combine(AppContext.BaseDirectory, "Assets", "winc-formats.json");
        if (!File.Exists(path))
            return;

        try
        {
            var root = JsonNode.Parse(File.ReadAllText(path)) as JsonObject;
            if (root is null)
                return;

            List<string> ReadList(string key, bool dotPrefix)
            {
                var list = new List<string>();
                if (root[key] is JsonArray arr)
                {
                    foreach (var item in arr)
                    {
                        var val = item?.GetValue<string>();
                        if (!string.IsNullOrWhiteSpace(val))
                            list.Add(dotPrefix ? "." + val : val);
                    }
                }
                return list;
            }

            _formatGroups.Add((_isZh ? "Web 与前端" : "Web & Frontend", ReadList("code_web", true)));
            _formatGroups.Add((_isZh ? "系统与后端" : "Systems & Backend", ReadList("code_systems", true)));
            _formatGroups.Add((_isZh ? "脚本与终端" : "Scripts & Shell", ReadList("code_scripts", true)));
            _formatGroups.Add((_isZh ? "配置与数据" : "Config & Data", ReadList("code_config", true)));
            _formatGroups.Add((_isZh ? "文档与标记" : "Docs & Markup", ReadList("code_docs", true)));
            _formatGroups.Add((_isZh ? "其他语言" : "Other Languages", ReadList("code_other", true)));
            _formatGroups.Add((_isZh ? "特殊文件名（无需扩展名）" : "Special Filenames", ReadList("special_names", false)));
            _formatGroups.Add((_isZh ? "图片与 SVG" : "Images & SVG", ReadList("images", true)));
            _formatGroups.Add((_isZh ? "PDF 与 Office / 电子书" : "PDF, Office & EPUB", [.. ReadList("pdf", true), .. ReadList("office", true)]));
        }
        catch
        {
            // Keep settings UI resilient if catalog JSON cannot be read.
        }
    }

    private void RenderFormatGroups(string filter)
    {
        FormatGroupsPanel.Children.Clear();
        var query = filter.Trim().TrimStart('.').ToLowerInvariant();
        var secondary = Application.Current.Resources["TextFillColorSecondaryBrush"] as Microsoft.UI.Xaml.Media.Brush;
        var any = false;

        foreach (var (label, items) in _formatGroups)
        {
            var matched = string.IsNullOrEmpty(query)
                ? items
                : items.Where(i => i.TrimStart('.').Contains(query, StringComparison.OrdinalIgnoreCase)).ToList();
            if (matched.Count == 0)
                continue;

            any = true;
            var groupPanel = new StackPanel { Spacing = 2 };
            groupPanel.Children.Add(new TextBlock
            {
                Text = $"{label} ({matched.Count})",
                FontSize = 12,
                FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
            });
            groupPanel.Children.Add(new TextBlock
            {
                Text = string.Join("  ", matched),
                TextWrapping = TextWrapping.Wrap,
                FontSize = 12,
                IsTextSelectionEnabled = true,
                Foreground = secondary,
            });
            FormatGroupsPanel.Children.Add(groupPanel);
        }

        if (!any)
        {
            FormatGroupsPanel.Children.Add(new TextBlock
            {
                Text = _isZh ? "未找到匹配的扩展名或文件名" : "No matching extensions or filenames",
                FontSize = 12,
                Foreground = secondary,
            });
        }
    }

    private void OpenWincBtn_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            Directory.CreateDirectory(PeekConfig.ConfigDir);
            var psi = new ProcessStartInfo(PeekConfig.WincExePath) { UseShellExecute = false };
            psi.Environment["APPDATA"] = PeekConfig.ConfigDir;
            var localAppData = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            if (!string.IsNullOrEmpty(localAppData))
            {
                var isolatedLocal = Path.Combine(localAppData, "WincPeek");
                Directory.CreateDirectory(isolatedLocal);
                psi.Environment["LOCALAPPDATA"] = isolatedLocal;
            }
            Process.Start(psi);
        }
        catch
        {
            // Ignore if winc.exe is missing.
        }
    }

    private void OpenConfigBtn_Click(object sender, RoutedEventArgs e)
    {
        Directory.CreateDirectory(PeekConfig.ConfigDir);
        Process.Start(new ProcessStartInfo("explorer.exe", $"\"{PeekConfig.ConfigDir}\"") { UseShellExecute = true });
    }

    private void ExitBtn_Click(object sender, RoutedEventArgs e)
    {
        PeekConfig.NotifyDaemonQuit();
        Close();
    }

    private void CancelBtn_Click(object sender, RoutedEventArgs e)
    {
        Close();
    }

    private void SaveBtn_Click(object sender, RoutedEventArgs e)
    {
        var cfg = new PeekConfig
        {
            Enabled = EnabledToggle.IsOn,
            Explorer = ExplorerToggle.IsOn,
            Desktop = DesktopToggle.IsOn,
            ShowTrayIcon = TrayToggle.IsOn,
            AllFiles = AllFilesToggle.IsOn,
            PreviewMarkdown = MarkdownCheck.IsChecked == true,
            PreviewCode = CodeCheck.IsChecked == true,
            PreviewText = TextCheck.IsChecked == true,
            PreviewImages = ImagesCheck.IsChecked == true,
            PreviewPdf = PdfCheck.IsChecked == true,
            PreviewOffice = OfficeCheck.IsChecked == true,
            CustomExtensions = CustomExtBox.Text.Trim(),
        };
        cfg.Save();
        var mode = WincThemeCombo.SelectedIndex switch
        {
            1 => "light",
            2 => "dark",
            _ => "auto",
        };
        PeekConfig.SaveWincThemes(
            mode,
            SelectedThemeId(LightThemeCombo, "winc-day"),
            SelectedThemeId(DarkThemeCombo, "winc-night"));
        PeekConfig.SetAutoStart(AutoStartToggle.IsOn);
        PeekConfig.NotifyDaemonReload();
        Close();
    }
}
