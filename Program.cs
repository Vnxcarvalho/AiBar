using System.Windows;

namespace AiBar;

static class Program
{
    [STAThread]
    static int Main(string[] args)
    {
        // Chamado pelo Claude Code (status line): recebe JSON no stdin, grava os limites e sai.
        if (args.Contains("--capture")) return ClaudeCapture.Run();

        if (args.Contains("--connect")) { ClaudeSetup.Connect(); return 0; }
        if (args.Contains("--disconnect")) { ClaudeSetup.Disconnect(); return 0; }

        using var single = new Mutex(true, "AiBar.SingleInstance", out var first);
        using var open = new EventWaitHandle(false, EventResetMode.AutoReset, "AiBar.OpenSettings");
        var startup = args.Contains("--startup");
        // Já está aberto: só pede para a outra instância mostrar as configurações.
        if (!first) { if (!startup) open.Set(); return 0; }

        var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
        var bar = new Bar();
        ThreadPool.RegisterWaitForSingleObject(open, (_, _) => app.Dispatcher.BeginInvoke(bar.OpenSettings), null, -1, false);
        // Cartões pequenos e quase estáticos: desenhar pela CPU dispensa os buffers da placa de vídeo.
        System.Windows.Media.RenderOptions.ProcessRenderMode = System.Windows.Interop.RenderMode.SoftwareOnly;
        app.Startup += (_, _) => { bar.Start(); if (!startup) bar.OpenSettings(); };
        app.Run();
        return 0;
    }
}
