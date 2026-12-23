using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Threading;
using Microsoft.Win32;

namespace AiBar;

/// <summary>Controla os cartões: quais existem, o que mostram e onde ficam.</summary>
class Bar
{
    const double MaxStretch = 80, MaxWidth = 230; // DIP; largura máxima por IA

    readonly Dictionary<string, CardWindow> _cards = [];
    readonly StackPanel _details = new() { MinWidth = 230 };
    readonly Border _panel;
    readonly Popup _popup;
    readonly Native.WinEventProc _onForeground; // referência viva: o Windows guarda o ponteiro
    CardWindow? _hovered;
    SettingsWindow? _settings;
    List<CardWindow> _order = [];
    Zones _zones;
    bool _widestIsLeft = true;
    readonly long _started = Environment.TickCount64;
    FileSystemWatcher? _files;
    int _pending;

    public Bar()
    {
        _panel = new() { Child = _details, CornerRadius = new(8), Padding = new(14), BorderThickness = new(1) };
        _popup = new() { Child = _panel, Placement = PlacementMode.Top, VerticalOffset = -8, AllowsTransparency = true };
        _onForeground = (_, _, _, _, _, _, _) => { TaskbarSpace.Nudge(); PlaceAll(); };
    }

    public void Start()
    {
        Native.SetWinEventHook(3, 3, 0, _onForeground, 0, 0, 0);
        _ = Task.Run(Antigravity.PollAsync);
        TaskbarSpace.Changed += Refresh;

        // Dados novos chegam pelo aviso do sistema de arquivos, sem reler os arquivos a toda hora.
        Directory.CreateDirectory(Store.UsageDir);
        _files = new(Store.UsageDir, "*.json") { NotifyFilter = NotifyFilters.FileName | NotifyFilters.LastWrite };
        _files.Changed += (_, _) => Refresh();
        _files.Created += (_, _) => Refresh();
        _files.Renamed += (_, _) => Refresh();
        _files.Deleted += (_, _) => Refresh();
        _files.EnableRaisingEvents = true;

        // Só o que não gera aviso: tela cheia e tema (barato, a cada 2s) e limites que renovaram (a cada 30s).
        var beats = 0;
        var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(2) };
        timer.Tick += (_, _) => { if (++beats % 15 == 0 || IsLight() != Views.Light) Tick(); else PlaceAll(); };
        timer.Start();
        _ = Task.Run(TaskbarSpace.WatchAsync);
        Tick();
    }

    static bool IsLight() => Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "SystemUsesLightTheme", 0) is 1;

    /// <summary>Pede um Tick; vários avisos seguidos viram um só. Pode ser chamado de qualquer thread.</summary>
    void Refresh()
    {
        if (Interlocked.Exchange(ref _pending, 1) == 1) return;
        Application.Current?.Dispatcher.BeginInvoke(() => { _pending = 0; Tick(); }, DispatcherPriority.Background);
    }

    void Tick()
    {
        if (_cards.Values.Any(c => c.Dragging)) return;
        Views.Light = IsLight();

        var usage = Store.ReadAll().Where(u => Settings.Current.Shows(u.Name)).ToList();
        List<(string Key, List<AiUsage> Usage)> wanted = Settings.Current.Separate && usage.Count > 0
            ? usage.Select(u => (u.Name, new List<AiUsage> { u })).ToList()
            : [("*", usage)];

        foreach (var gone in _cards.Keys.Except(wanted.Select(w => w.Key)).ToList())
        {
            if (_hovered == _cards[gone]) HideDetails();
            _cards[gone].Close();
            _cards.Remove(gone);
        }
        _order = wanted.Select(w => { var c = _cards.GetValueOrDefault(w.Key) ?? Create(w.Key); c.Usage = w.Usage; return c; }).ToList();
        Arrange();
        PlaceAll();
        if (_popup.IsOpen) FillDetails();
    }

    CardWindow Create(string key)
    {
        var c = _cards[key] = new CardWindow(key);
        c.Hovered += x => { _hovered = x; FillDetails(); _popup.PlacementTarget = x; _popup.IsOpen = true; };
        c.Unhovered += _ => HideDetails();
        c.DragStarted += _ => HideDetails();
        c.Dragged += Dragging;
        c.Dropped += Drop;
        c.MenuRequested += OpenMenu;
        return c;
    }

    // ---------- posição ----------

    void Arrange()
    {
        var mon = Native.Primary().Monitor;
        var (max, bar) = Native.Taskbar(mon);
        var scale = (bar is null ? Native.GetDpiForSystem() : Native.GetDpiForWindow(Native.FindWindowEx(0, 0, "Shell_TrayWnd", null))) / 96.0;
        var buttons = bar is null ? new([], []) : TaskbarSpace.Now;
        // Sem a medida dos ícones a posição sairia errada: espera um pouco.
        if (bar is not null && buttons.Icons.Length == 0 && Environment.TickCount64 - _started < 10_000) return;
        _zones = Layout.Measure(buttons.Icons, buttons.Others, mon.Left, max);

        // Só troca de lado sozinho se a diferença compensar, para não ficar pulando.
        if (Math.Abs(_zones.LeftRoom - _zones.RightRoom) > 60) _widestIsLeft = _zones.LeftRoom > _zones.RightRoom;
        var s = Settings.Current;
        List<CardWindow> left = [], right = [];
        foreach (var c in _order)
        {
            var toLeft = s.Position switch
            {
                Placement.Clock => false,
                Placement.Manual when s.LeftOfIcons.Contains(c.Key) => true,
                Placement.Manual when s.RightOfIcons.Contains(c.Key) => false,
                _ => _widestIsLeft
            };
            (toLeft ? left : right).Add(c);
        }
        if (s.Position == Placement.Manual)
        {
            left = left.OrderBy(c => s.LeftOfIcons.IndexOf(c.Key)).ToList();
            right = right.OrderBy(c => s.RightOfIcons.IndexOf(c.Key)).ToList();
        }
        // Lado cheio: o cartão mais distante dos ícones passa para o outro, se lá couber.
        bool Fits(int room, IEnumerable<CardWindow> cards) => cards.Sum(c => (int)Math.Ceiling(Measure(c, 2, 0) * scale) + Layout.Pad) + Layout.Pad <= room;
        while (left.Count > 0 && !Fits(_zones.LeftRoom, left) && Fits(_zones.RightRoom, right.Append(left[0]))) { right.Insert(0, left[0]); left.RemoveAt(0); }
        while (right.Count > 0 && !Fits(_zones.RightRoom, right) && Fits(_zones.LeftRoom, left.Append(right[^1]))) { left.Add(right[^1]); right.RemoveAt(right.Count - 1); }

        Apply(left, _zones.LeftRoom, w => Layout.StackLeftOf(_zones.Icons.Left, w));
        Apply(right, _zones.RightRoom, w => s.Position == Placement.Clock ? Layout.StackLeftOf(_zones.FreeRight, w) : Layout.StackRightOf(_zones.Icons.Right, w));

        void Apply(List<CardWindow> cards, int room, Func<IReadOnlyList<int>, int[]> stack)
        {
            var each = Layout.RoomEach(room, cards.Count) / scale;
            var widths = cards.Select(c =>
            {
                var (level, stretch) = Fit(c, Math.Min(each, MaxWidth * Math.Max(1, c.Usage.Count)));
                var key = $"{Views.Light}{s.Advanced}{level}/{stretch}/{(c.Usage.Count == 0 ? EmptyText() : "")}"
                    + string.Join("|", c.Usage.Select(u => u.Name + u.Color + string.Join(",", u.Limits.Select(l => l.Label + l.Current))));
                if (!c.Dragging) c.Draw(key, () => Views.Card(c.Usage, EmptyText(), level, stretch));
                return (int)Math.Round(Measure(c, level, stretch) * scale);
            }).ToList();
            var rights = stack(widths);
            for (var i = 0; i < cards.Count; i++)
            {
                if (cards[i].Dragging) continue;
                cards[i].Right = rights[i];
                if (!cards[i].IsVisible) cards[i].Show();
            }
        }
    }

    /// <summary>Lado e ordem de cada cartão conforme onde estão na tela agora.</summary>
    bool ReadOrder()
    {
        var s = Settings.Current;
        var cards = _cards.Values.OrderBy(c => c.Center).ToList();
        // IAs ocultas (ou o cartão "juntas") mantêm o lugar que tinham.
        List<string> Side(bool left, List<string> old) => cards.Where(c => c.Center < _zones.Middle == left).Select(c => c.Key)
            .Concat(old.Where(k => !_cards.ContainsKey(k))).ToList();
        var (l, r) = (Side(true, s.LeftOfIcons), Side(false, s.RightOfIcons));
        if (s.Position == Placement.Manual && l.SequenceEqual(s.LeftOfIcons) && r.SequenceEqual(s.RightOfIcons)) return false;
        (s.LeftOfIcons, s.RightOfIcons) = (l, r);
        return true;
    }

    static double Measure(CardWindow c, int level, double stretch)
    {
        var card = Views.Card(c.Usage, EmptyText(), level, stretch);
        card.Measure(new(double.PositiveInfinity, double.PositiveInfinity));
        return card.DesiredSize.Width;
    }

    /// <summary>A versão mais completa que cabe; o que sobrar alonga as barras de avanço.</summary>
    static (int Level, double Stretch) Fit(CardWindow c, double room)
    {
        for (var level = 0; ; level++)
        {
            var left = room - Measure(c, level, 0);
            if (left < 0 && level < 2) continue;
            // Em passos de 4, para não redesenhar a cada pequena variação.
            return (level, Math.Clamp(Math.Floor(left / Math.Max(1, c.Usage.Count) / 4) * 4, 0, MaxStretch));
        }
    }

    void PlaceAll()
    {
        var full = Native.FullscreenApp(Native.Primary().Monitor);
        if (full) HideDetails();
        foreach (var c in _cards.Values)
        {
            c.Opacity = full ? 0 : 1;
            c.IsHitTestVisible = !full;
            if (!full && !c.Dragging) c.Place();
        }
    }

    /// <summary>Enquanto arrasta, os outros cartões abrem espaço.</summary>
    void Dragging(CardWindow moved)
    {
        if (!ReadOrder()) return;
        var changedMode = Settings.Current.Position != Placement.Manual;
        Settings.Current.Position = Placement.Manual;
        Arrange();
        if (changedMode) _settings?.Build();
    }

    /// <summary>Ao soltar, o cartão é puxado para junto dos ícones.</summary>
    void Drop(CardWindow moved)
    {
        Settings.Current.Save();
        Tick();
    }

    // ---------- detalhes, configurações e menu ----------

    static string EmptyText() =>
        !Views.Logos.Keys.Any(Settings.Current.Shows) ? "Nenhuma IA selecionada"
        : Settings.Current.Shows("Claude") && !ClaudeSetup.Connected ? "Clique direito para conectar"
        : "Aguardando dados…";

    void HideDetails() { _popup.IsOpen = false; _hovered = null; }

    void FillDetails()
    {
        if (_hovered is null) return;
        _panel.Background = Views.Brush(Views.Light ? "#F9F9F9" : "#2B2B2B");
        _panel.BorderBrush = Views.Brush(Views.Light ? "#D5D5D5" : "#454545");
        Views.Details(_details, _hovered.Usage);
        if (_hovered.Usage.Count == 0)
            _details.Children.Add(Views.Text(EmptyText() == "Aguardando dados…"
                ? "Os dados do Claude chegam após a próxima resposta no terminal; os do Antigravity, em alguns segundos."
                : "Clique com o botão direito e abra as Configurações.", 0.9));
    }

    public void OpenSettings()
    {
        if (_settings is null)
        {
            _settings = new SettingsWindow(Tick);
            _settings.Closed += (_, _) => _settings = null;
            _settings.Show();
        }
        if (_settings.WindowState == WindowState.Minimized) _settings.WindowState = WindowState.Normal;
        _settings.Activate();
    }

    void OpenMenu(CardWindow card)
    {
        HideDetails();
        var menu = new ContextMenu { PlacementTarget = card, Placement = PlacementMode.Top };
        void Add(string text, Action act)
        {
            var i = new MenuItem { Header = text };
            i.Click += (_, _) => act();
            menu.Items.Add(i);
        }
        Add("Configurações…", OpenSettings);
        menu.Items.Add(new Separator());
        Add("Sair", () => Application.Current.Shutdown());
        card.TakeFocus(); // sem foco, o menu não fecharia ao clicar fora
        menu.IsOpen = true;
    }
}
