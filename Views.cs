using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace AiBar;

/// <summary>Desenho dos cartões e do painel de detalhes.</summary>
static class Views
{
    public static readonly Dictionary<string, ImageSource> Logos = new()
    {
        ["Claude"] = new BitmapImage(new("pack://application:,,,/Assets/claude.png")),
        ["Antigravity"] = new BitmapImage(new("pack://application:,,,/Assets/antigravity.png")),
    };
    static readonly FontFamily Font = new("Segoe UI Variable Text, Segoe UI");

    /// <summary>Tema claro na barra de tarefas?</summary>
    public static bool Light;

    public static Border Card(List<AiUsage> usage, string emptyText, int level, double stretch)
    {
        UIElement child;
        if (usage.Count > 0) child = Row(usage, level, stretch);
        else
        {
            var hint = new StackPanel { Orientation = Orientation.Horizontal };
            hint.Children.Add(Dot("#D97757"));
            hint.Children.Add(Text(emptyText, 0.8));
            child = hint;
        }
        return new()
        {
            // O Windows impõe uma largura mínima à janela; à direita, a sobra fica invisível do outro lado.
            HorizontalAlignment = HorizontalAlignment.Right,
            Child = child, CornerRadius = new(10), Padding = new(8, 0, 9, 0), Height = 46,
            BorderThickness = new(1), BorderBrush = Brush(Light ? "#20000000" : "#28FFFFFF"), Background = Hover(false)
        };
    }

    public static void Details(StackPanel panel, List<AiUsage> usage)
    {
        panel.Children.Clear();
        foreach (var u in usage)
        {
            panel.Children.Add(new Border { Child = Text(u.Name, 1, FontWeights.SemiBold, 14), Margin = new(0, panel.Children.Count > 0 ? 14 : 0, 0, 2) });
            string? group = null;
            foreach (var l in u.Limits)
            {
                if (l.Group is not null && l.Group != group)
                    panel.Children.Add(new Border { Child = Text(group = l.Group, 0.8, FontWeights.SemiBold), Margin = new(0, 8, 0, 0) });
                var head = new DockPanel { Margin = new(0, 8, 0, 4) };
                var pct = Text($"{l.Current:0}% usado", 1);
                DockPanel.SetDock(pct, Dock.Right);
                head.Children.Add(pct);
                head.Children.Add(Text(l.Label switch { "5h" => "Sessão (5 horas)", "7d" => "Semana (7 dias)", _ => l.Label }, 1));
                panel.Children.Add(head);
                panel.Children.Add(Meter(l.Current, u.Color, 230));
                panel.Children.Add(new Border { Child = Text(ResetText(l), 0.65, size: 11), Margin = new(0, 4, 0, 0) });
            }
            panel.Children.Add(new Border { Child = Text("Atualizado " + Ago(u.UpdatedAt), 0.5, size: 11), Margin = new(0, 10, 0, 0) });
        }
    }


    /// <param name="level">0 = completo, 1 = compacto, 2 = mínimo, com a barra embaixo do número.</param>
    public static UIElement Item(AiUsage u, bool gap, int level, double stretch)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Margin = new(gap ? (level == 0 ? 16 : 10) : 0, 0, 0, 0) };
        row.Children.Add(IconFor(u, level == 0 ? 32 : 26));
        var lines = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Margin = new(level == 0 ? 9 : 6, 0, 0, 0) };
        // Com vários grupos (Antigravity), a barra mostra o mais usado de cada período.
        foreach (var l in u.Limits.GroupBy(l => l.Label).Select(g => g.MaxBy(l => l.Current)!)
            .Take(Settings.Current.Advanced ? 2 : 1))
            lines.Children.Add(level == 2 ? StackedLine(l, u.Color, stretch) : InlineLine(l, u.Color, level == 0, stretch));
        row.Children.Add(lines);
        return row;
    }

    public static UIElement InlineLine(Limit l, string color, bool full, double stretch)
    {
        var line = new StackPanel { Orientation = Orientation.Horizontal, Height = 19 };
        line.Children.Add(full
            ? Text(l.Label switch { "5h" => "Sessão", "7d" => "Semana", _ => l.Label }, 1, FontWeights.SemiBold, 12, 54)
            : Text(l.Label, 0.75, FontWeights.SemiBold, 11.5, 19));
        line.Children.Add(Meter(l.Current, color, (full ? 64 : 30) + stretch, 6));
        line.Children.Add(Text($"{l.Current:0}%", 1, FontWeights.SemiBold, full ? 12 : 11.5, full ? 38 : 34, TextAlignment.Right));
        return line;
    }

    public static UIElement StackedLine(Limit l, string color, double stretch)
    {
        var width = 52 + stretch;
        var text = new Grid { Width = width, Height = 15 };
        text.Children.Add(Text(l.Label, 0.75, FontWeights.SemiBold, 11));
        text.Children.Add(Text($"{l.Current:0}%", 1, FontWeights.SemiBold, 11, align: TextAlignment.Right));
        var line = new StackPanel { Margin = new(0, 0, 0, 2) };
        line.Children.Add(text);
        line.Children.Add(Meter(l.Current, color, width, 4));
        return line;
    }

    public static StackPanel Row(List<AiUsage> usage, int level, double stretch)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
        foreach (var u in usage) row.Children.Add(Item(u, row.Children.Count > 0, level, stretch));
        return row;
    }

    // ---------- detalhes ----------

    public static string ResetText(Limit l)
    {
        if (l.ResetsAt <= 0) return "";
        if (l.Expired) return "Já renovou; aguardando novo uso";
        var at = DateTimeOffset.FromUnixTimeSeconds(l.ResetsAt).LocalDateTime;
        var left = at - DateTime.Now;
        var span = left.TotalDays >= 1 ? $"{(int)left.TotalDays}d {left.Hours}h" : left.TotalHours >= 1 ? $"{left.Hours}h {left.Minutes}min" : $"{Math.Max(1, left.Minutes)}min";
        return $"Renova em {span} ({(at.Date == DateTime.Today ? $"{at:HH:mm}" : $"{at:dd/MM HH:mm}")})";
    }

    public static string Ago(long unix)
    {
        var t = DateTimeOffset.UtcNow - DateTimeOffset.FromUnixTimeSeconds(unix);
        return t.TotalMinutes < 1 ? "agora" : t.TotalHours < 1 ? $"há {(int)t.TotalMinutes}min" : t.TotalDays < 1 ? $"há {(int)t.TotalHours}h" : $"há {(int)t.TotalDays}d";
    }

    // ---------- peças ----------

    public static Brush Brush(string hex)
    {
        try { return (Brush)new BrushConverter().ConvertFromString(hex)!; } catch { return Brushes.Gray; }
    }

    public static Brush Hover(bool on) => Brush(on ? (Light ? "#FFFFFF" : "#333333") : (Light ? "#F3F3F3" : "#1F1F1F"));

    public static Border Dot(string color) => new()
    { Width = 10, Height = 10, CornerRadius = new(5), Background = Brush(color), Margin = new(0, 0, 7, 0), VerticalAlignment = VerticalAlignment.Center };

    /// <summary>Logo oficial (Assets/nome.png) ou, para as demais IAs, um quadrado com a inicial.</summary>
    public static UIElement IconFor(AiUsage u, double size)
    {
        if (Logos.TryGetValue(u.Name, out var logo))
        {
            var img = new Image { Source = logo, Width = size, Height = size, VerticalAlignment = VerticalAlignment.Center };
            RenderOptions.SetBitmapScalingMode(img, BitmapScalingMode.HighQuality);
            return img;
        }
        return new Border
        {
            Width = size, Height = size, CornerRadius = new(6), Background = Brush(u.Color), VerticalAlignment = VerticalAlignment.Center,
            Child = new TextBlock { Text = u.Name[..Math.Min(1, u.Name.Length)], FontSize = 14, FontWeight = FontWeights.Bold,
                Foreground = Brushes.White, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center }
        };
    }

    public static TextBlock Text(string s, double opacity, FontWeight? weight = null, double size = 12, double width = double.NaN, TextAlignment align = TextAlignment.Left) => new()
    {
        Text = s, Opacity = opacity, FontWeight = weight ?? FontWeights.Normal, FontSize = size, Width = width, TextAlignment = align,
        Foreground = Light ? Brush("#1B1B1B") : Brushes.White, VerticalAlignment = VerticalAlignment.Center,
        FontFamily = Font, TextWrapping = TextWrapping.Wrap, MaxWidth = 260
    };

    public static UIElement Meter(double pct, string color, double width, double height = 5)
    {
        var fill = pct >= 90 ? "#E5484D" : pct >= 70 ? "#F5A524" : color;
        var g = new Grid { Width = width, Height = height, VerticalAlignment = VerticalAlignment.Center };
        g.Children.Add(new Border { CornerRadius = new(height / 2), Background = Brush(Light ? "#25000000" : "#35FFFFFF") });
        g.Children.Add(new Border { CornerRadius = new(height / 2), Background = Brush(fill), Width = width * pct / 100, HorizontalAlignment = HorizontalAlignment.Left });
        return g;
    }
}
