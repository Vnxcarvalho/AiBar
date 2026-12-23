using System.Diagnostics;
using System.IO;
using System.Text;
using System.Text.Json;

namespace AiBar;

/// <summary>Consulta a CLI oficial do Antigravity (`agy usage --json`, v1.5.22+). Não gasta cota.</summary>
public static class Antigravity
{
    static readonly TimeSpan Every = TimeSpan.FromMinutes(5), MaxWait = TimeSpan.FromMinutes(40);

    static string? FindCli() => (Environment.GetEnvironmentVariable("PATH") ?? "").Split(';', StringSplitOptions.RemoveEmptyEntries)
        .Append(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "agy", "bin"))
        .Select(d => Path.Combine(d.Trim('"', ' '), "agy.exe")).FirstOrDefault(File.Exists);

    public static async Task PollAsync()
    {
        var wait = Every;
        while (true)
        {
            if (!Settings.Current.Shows("Antigravity")) { await Task.Delay(2000); continue; }
            var ok = true;
            if (FindCli() is { } cli)
                try { Save(await Query(cli)); }
                catch (Exception e)
                {
                    ok = false; // mantém o último dado; o detalhe mostra há quanto tempo foi atualizado
                    try { File.WriteAllText(Path.Combine(Store.Root, "antigravity-erro.txt"), $"{DateTime.Now:g} {e.Message}"); } catch (IOException) { }
                }
            wait = ok ? Every : wait * 2 < MaxWait ? wait * 2 : MaxWait;
            await Task.Delay(wait);
        }
    }

    static async Task<string> Query(string cli)
    {
        Directory.CreateDirectory(Store.Root);
        var info = new ProcessStartInfo(cli, "usage --json")
        {
            UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = Store.Root,
            RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true,
            StandardOutputEncoding = Encoding.UTF8
        };
        using var p = Process.Start(info)!;
        p.StandardInput.Close();
        using var limit = new CancellationTokenSource(TimeSpan.FromSeconds(45));
        try
        {
            var output = p.StandardOutput.ReadToEndAsync(limit.Token);
            var error = p.StandardError.ReadToEndAsync(limit.Token);
            await p.WaitForExitAsync(limit.Token);
            var text = await output;
            return p.ExitCode == 0 ? text : throw new InvalidOperationException($"agy saiu com código {p.ExitCode}: {await error}");
        }
        catch (OperationCanceledException) { p.Kill(true); throw new TimeoutException("agy não respondeu em 45s"); }
    }

    public static void Save(string json)
    {
        using var doc = JsonDocument.Parse(json);
        var limits = new List<Limit>();
        foreach (var g in doc.RootElement.GetProperty("command").GetProperty("data").GetProperty("groups").EnumerateArray())
        {
            var group = g.GetProperty("name").GetString() switch
            { "Gemini Models" => "Gemini", "Claude and GPT models" => "Claude e GPT", var n => n };
            foreach (var b in g.GetProperty("buckets").EnumerateArray())
            {
                if (b.TryGetProperty("disabled", out var off) && off.ValueKind == JsonValueKind.True) continue;
                // Alguns planos informam só uma quantidade, que não dá para converter em porcentagem.
                if (!b.TryGetProperty("remaining_fraction", out var left) || left.ValueKind != JsonValueKind.Number) continue;
                var window = b.TryGetProperty("window", out var w) ? w.GetString() : null;
                var reset = b.TryGetProperty("reset_time", out var t) && DateTimeOffset.TryParse(t.GetString(), out var at) ? at.ToUnixTimeSeconds() : 0;
                limits.Add(new(window == "weekly" ? "7d" : window ?? "?", Math.Round((1 - left.GetDouble()) * 100, 1), reset, group));
            }
        }
        if (limits.Count == 0) throw new InvalidDataException("agy não informou nenhum limite em porcentagem");
        // Sessão antes da semana, mantendo a ordem dos grupos.
        limits = limits.GroupBy(l => l.Group).SelectMany(g => g.OrderBy(l => l.Label == "7d")).ToList();
        Store.Write(Path.Combine(Store.UsageDir, "antigravity.json"),
            new("Antigravity", "#4285F4", DateTimeOffset.UtcNow.ToUnixTimeSeconds(), limits));
    }
}
