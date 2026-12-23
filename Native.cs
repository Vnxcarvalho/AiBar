using System.Runtime.InteropServices;
using System.Text;

namespace AiBar;

static class Native
{
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct Point { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] struct MonitorInfo { public int Size; public Rect Monitor, Work; public int Flags; }
    public delegate void WinEventProc(nint hook, uint ev, nint hwnd, int obj, int child, uint thread, uint time);

    [DllImport("user32", CharSet = CharSet.Unicode)] public static extern nint FindWindowEx(nint parent, nint after, string cls, string? title);
    [DllImport("user32")] public static extern bool GetWindowRect(nint h, out Rect r);
    [DllImport("user32")] public static extern bool IsWindowVisible(nint h);
    [DllImport("user32")] public static extern bool GetCursorPos(out Point p);
    [DllImport("user32")] public static extern bool SetForegroundWindow(nint h);
    [DllImport("user32")] public static extern bool SetWindowPos(nint h, nint after, int x, int y, int w, int hgt, uint flags);
    [DllImport("user32", EntryPoint = "GetWindowLongPtrW")] public static extern nint GetWindowLongPtr(nint h, int i);
    [DllImport("user32", EntryPoint = "SetWindowLongPtrW")] public static extern nint SetWindowLongPtr(nint h, int i, nint v);
    [DllImport("user32")] public static extern nint SetWinEventHook(uint min, uint max, nint mod, WinEventProc cb, uint pid, uint tid, uint flags);
    [DllImport("user32")] static extern nint GetForegroundWindow();
    [DllImport("user32")] static extern nint MonitorFromPoint(Point p, uint flags);
    [DllImport("user32")] static extern bool GetMonitorInfo(nint m, ref MonitorInfo i);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassName(nint h, StringBuilder s, int n);

    [DllImport("user32")] public static extern uint GetDpiForWindow(nint h);
    [DllImport("user32")] public static extern uint GetDpiForSystem();

    /// <summary>Limites e área útil do monitor principal, em pixels físicos.</summary>
    public static (Rect Monitor, Rect Work) Primary()
    {
        var i = new MonitorInfo { Size = Marshal.SizeOf<MonitorInfo>() };
        GetMonitorInfo(MonitorFromPoint(default, 1), ref i);
        return (i.Monitor, i.Work);
    }

    /// <summary>Início da área do relógio e retângulo da barra de tarefas, se ela estiver visível embaixo.</summary>
    public static (int Right, Rect? Bar) Taskbar(Rect mon)
    {
        var bar = FindWindowEx(0, 0, "Shell_TrayWnd", null);
        if (bar == 0 || !IsWindowVisible(bar) || !GetWindowRect(bar, out var b)
            || b.Right - b.Left <= b.Bottom - b.Top || b.Top >= mon.Bottom - 10) return (mon.Right, null);
        var tray = FindWindowEx(bar, 0, "TrayNotifyWnd", null);
        return (tray != 0 && GetWindowRect(tray, out var t) && t.Left > b.Left ? t.Left : mon.Right, b);
    }

    /// <summary>Há um app em tela cheia (vídeo, jogo) no monitor principal?</summary>
    public static bool FullscreenApp(Rect mon)
    {
        var h = GetForegroundWindow();
        if (h == 0 || !IsWindowVisible(h) || !GetWindowRect(h, out var r)) return false;
        var cls = new StringBuilder(64);
        GetClassName(h, cls, 64);
        // Área de trabalho e telas do próprio Windows (Iniciar, Alt+Tab) também ocupam o monitor todo.
        if (cls.ToString() is "Progman" or "WorkerW" or "Windows.UI.Core.CoreWindow" or "XamlExplorerHostIslandWindow") return false;
        return r.Left <= mon.Left && r.Top <= mon.Top && r.Right >= mon.Right && r.Bottom >= mon.Bottom;
    }
}
