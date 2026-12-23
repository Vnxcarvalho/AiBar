using System.Windows.Automation;

namespace AiBar;

/// <summary>Descobre onde estão os botões da barra de tarefas, para o cartão não cobri-los.</summary>
static class TaskbarSpace
{
    public record Snapshot(Span[] Icons, Span[] Others);
    static volatile Snapshot _now = new([], []);
    public static Snapshot Now => _now;
    /// <summary>Os ícones mudaram de lugar (programa aberto ou fechado).</summary>
    public static event Action? Changed;

    public static async Task WatchAsync()
    {
        var isButton = new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Button);
        var burst = 0;
        while (true)
        {
            try
            {
                var bar = Native.FindWindowEx(0, 0, "Shell_TrayWnd", null);
                if (bar != 0 && Native.IsWindowVisible(bar))
                {
                    var cache = new CacheRequest();
                    cache.Add(AutomationElement.BoundingRectangleProperty);
                    cache.Add(AutomationElement.AutomationIdProperty);
                    using (cache.Activate())
                    {
                        var all = AutomationElement.FromHandle(bar).FindAll(TreeScope.Descendants, isButton).Cast<AutomationElement>()
                            .Select(e => (Box: e.Cached.BoundingRectangle, Weather: e.Cached.AutomationId == "WidgetsButton"))
                            .Where(b => !b.Box.IsEmpty && b.Box.Width > 0)
                            .Select(b => (Span: new Span((int)b.Box.Left, (int)b.Box.Right), b.Weather)).ToList();
                        Update(new(all.Where(b => !b.Weather).Select(b => b.Span).ToArray(), all.Where(b => b.Weather).Select(b => b.Span).ToArray()));
                    }
                }
                else Update(new([], []));
            }
            catch (Exception) { } // o Explorer pode estar reiniciando: mantém a última medida
            // Depois de uma troca de janela, mede algumas vezes enquanto os ícones se animam. Fora isso, quase dorme.
            if (burst > 0) await Task.Delay(Burst[^burst--]);
            else if (await _wake.WaitAsync(10_000)) { burst = Burst.Length - 1; await Task.Delay(Burst[0]); }
        }
    }

    static readonly int[] Burst = [120, 250, 500, 700];
    static readonly SemaphoreSlim _wake = new(0, 1);

    /// <summary>Avisa que uma janela abriu, fechou ou trocou de foco.</summary>
    public static void Nudge()
    {
        if (_wake.CurrentCount == 0) try { _wake.Release(); } catch (SemaphoreFullException) { }
    }

    static void Update(Snapshot s)
    {
        if (s.Icons.SequenceEqual(_now.Icons) && s.Others.SequenceEqual(_now.Others)) return;
        _now = s;
        Changed?.Invoke();
    }
}
