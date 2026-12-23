using System.Windows;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;

namespace AiBar;

/// <summary>Janela de um cartão sobre a barra de tarefas.</summary>
class CardWindow : Window
{
    string _drawn = "";
    (int Mouse, int Right)? _drag;
    bool _moved;
    nint _hwnd;
    int _target;
    double _at; // posição atual durante o deslize
    bool _placed, _sliding;

    /// <summary>Identifica a posição salva: nome da IA, ou "*" quando estão juntas.</summary>
    public string Key { get; }
    public List<AiUsage> Usage { get; set; } = [];
    /// <summary>Borda direita na tela (px). Mudanças deslizam, como os ícones da barra.</summary>
    public int Right
    {
        get => _target;
        set
        {
            _target = value;
            if (!_placed || Dragging) { _placed = true; _at = value; return; }
            if (_sliding || (int)_at == value) return;
            _sliding = true;
            CompositionTarget.Rendering += Slide;
        }
    }
    public bool Dragging => _drag is not null;

    public event Action<CardWindow>? Hovered, Unhovered, DragStarted, Dragged, Dropped, MenuRequested;

    public CardWindow(string key)
    {
        Key = key;
        Title = "AiBar " + key;
        WindowStyle = WindowStyle.None;
        AllowsTransparency = true;
        Background = Brushes.Transparent;
        ResizeMode = ResizeMode.NoResize;
        SizeToContent = SizeToContent.WidthAndHeight;
        ShowInTaskbar = false;
        ShowActivated = false;
        Topmost = true;

        SourceInitialized += (_, _) =>
        {
            _hwnd = new WindowInteropHelper(this).Handle;
            // Fora do Alt+Tab (TOOLWINDOW) e sem roubar o foco (NOACTIVATE).
            Native.SetWindowLongPtr(_hwnd, -20, Native.GetWindowLongPtr(_hwnd, -20) | 0x80 | 0x08000000);
        };
        SizeChanged += (_, _) => Place();
        MouseEnter += (_, _) => { Highlight(true); if (!Dragging) Hovered?.Invoke(this); };
        MouseLeave += (_, _) => { Highlight(false); Unhovered?.Invoke(this); };
        MouseLeftButtonDown += (_, _) => { Native.GetCursorPos(out var p); _moved = false; _drag = (p.X, (int)_at); CaptureMouse(); };
        MouseMove += (_, _) => Drag();
        MouseLeftButtonUp += (_, _) => ReleaseMouseCapture();
        LostMouseCapture += (_, _) => { if (_drag is null) return; _drag = null; if (_moved) Dropped?.Invoke(this); };
        MouseRightButtonUp += (_, _) => MenuRequested?.Invoke(this);
    }

    /// <summary>Redesenha só se algo visível mudou.</summary>
    public void Draw(string key, Func<UIElement> content)
    {
        if (key == _drawn) return;
        _drawn = key;
        Content = content();
        Highlight(IsMouseOver);
    }

    void Highlight(bool on) { if (Content is System.Windows.Controls.Border b) b.Background = Views.Hover(on); }

    void Drag()
    {
        if (_drag is not { } d) return;
        Native.GetCursorPos(out var p);
        if (!_moved)
        {
            if (Math.Abs(p.X - d.Mouse) < 6) return; // um clique com leve tremor não conta
            _moved = true;
            DragStarted?.Invoke(this);
        }
        Right = d.Right + p.X - d.Mouse;
        Place();
        Dragged?.Invoke(this);
    }

    void Slide(object? s, EventArgs e)
    {
        _at += (_target - _at) * 0.25;
        if (Dragging || Math.Abs(_target - _at) < 1)
        {
            CompositionTarget.Rendering -= Slide;
            _sliding = false;
            if (!Dragging) _at = _target;
        }
        Place();
    }

    /// <summary>Centro no destino; durante o arraste, é a posição do mouse.</summary>
    public int Center => _target - PixelWidth / 2;

    public int PixelWidth => Native.GetWindowRect(_hwnd, out var r) ? r.Right - r.Left : 0;

    public void Place()
    {
        if (_hwnd == 0 || !Native.GetWindowRect(_hwnd, out var me)) return;
        var (mon, work) = Native.Primary();
        int w = me.Right - me.Left, h = me.Bottom - me.Top;
        // Sem barra visível: logo acima da borda da área útil.
        var y = Native.Taskbar(mon).Bar is { } b ? b.Top + (b.Bottom - b.Top - h) / 2 : work.Bottom - h - 4;
        var x = Math.Clamp((int)Math.Round(_at) - w, mon.Left, Math.Max(mon.Left, mon.Right - w));
        // TOPMOST de novo a cada vez: a barra de tarefas também é topmost e sobe ao ser clicada.
        Native.SetWindowPos(_hwnd, -1, x, y, 0, 0, 0x0001 | 0x0010 | 0x0200); // NOSIZE | NOACTIVATE | NOOWNERZORDER
    }

    public void TakeFocus() => Native.SetForegroundWindow(_hwnd);
}
