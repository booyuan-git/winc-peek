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
        MarkdownCheck.Content = "Markdown (.md, .markdown, .mdx)";
        CodeCheck.Content = "代码与配置（130 种 Winc 语言 / 309 扩展名）";
        TextCheck.Content = "文本与数据 (.txt, .log, .csv, .tsv)";
        ImagesCheck.Content = "图片与 SVG (.png, .jpg, .webp, .svg)";
        PdfCheck.Content = "PDF 文档 (.pdf)";
        OfficeCheck.Content = "Office / 电子书 (.docx, .xlsx, .pptx, .epub)";
        CustomExtLabel.Text = "自定义扩展名（逗号或空格分隔）";
        CustomExtBox.PlaceholderText = "例如：vue, svelte, zig";
        AllFormatsHeader.Text = "查看全部支持格式（130 种语言 / 309 扩展名 / 102 特殊文件名）";
        FormatSearchBox.PlaceholderText = "输入扩展名或文件名筛选，例如：zig, Dockerfile";
        WincSectionTitle.Text = "Winc 外观与预览";
        WincThemeLabel.Text = "预览主题";
        WincThemeDesc.Text = "自动与已安装的 Winc 复用 %APPDATA%\\winc\\config.json";
        ThemeAutoItem.Content = "跟随系统";
        ThemeLightItem.Content = "浅色";
        ThemeDarkItem.Content = "深色";
        OpenWincLabel.Text = "字体、配色与更多设置";
        OpenWincDesc.Text = "直接拉起内置 Winc 窗口，使用其原生设置修改字体和主题";
        OpenWincBtn.Content = "打开 Winc";
        OpenConfigBtn.Content = "打开配置目录";
        ExitBtn.Content = "退出程序";
        CancelBtn.Content = "取消";
        SaveBtn.Content = "保存并应用";
    }

    private void LoadValues()
    {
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
        WincThemeCombo.SelectedIndex = PeekConfig.LoadWincTheme() switch
        {
            "light" => 1,
            "dark" => 2,
            _ => 0,
        };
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
            Process.Start(new ProcessStartInfo(PeekConfig.WincExePath) { UseShellExecute = true });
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
        var theme = WincThemeCombo.SelectedIndex switch
        {
            1 => "light",
            2 => "dark",
            _ => "auto",
        };
        PeekConfig.SaveWincTheme(theme);
        PeekConfig.SetAutoStart(AutoStartToggle.IsOn);
        PeekConfig.NotifyDaemonReload();
        Close();
    }
}
