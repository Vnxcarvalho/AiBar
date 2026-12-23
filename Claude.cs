using System.IO;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace AiBar;

public static class ClaudeCapture
{
    static readonly (string Key, string Label)[] Windows = [("five_hour", "5h"), ("seven_day", "7d")];

    public static int Run()
    {
        try
        {
            using var input = new StreamReader(Console.OpenStandardInput(), Encoding.UTF8);
            using var doc = JsonDocument.Parse(input.ReadToEnd());
            var limits = new List<Limit>();
            if (doc.RootElement.TryGetProperty("rate_limits", out var rl) && rl.ValueKind == JsonValueKind.Object)
                foreach (var (key, label) in Windows)
                    if (rl.TryGetProperty(key, out var w) && w.ValueKind == JsonValueKind.Object
                        && w.TryGetProperty("used_percentage", out var p) && p.ValueKind == JsonValueKind.Number
                        && w.TryGetProperty("resets_at", out var r) && r.ValueKind == JsonValueKind.Number)
                        limits.Add(new(label, p.GetDouble(), (long)r.GetDouble()));

            if (limits.Count > 0) limits = Save(limits);
            // O que for impresso aqui aparece na status line do Claude Code.
            using var output = Console.OpenStandardOutput();
            output.Write(Encoding.UTF8.GetBytes(string.Join("  ", limits.Select(l => $"{l.Label} {l.Current:0}%"))));
            return 0;
        }
        catch (Exception e) { Console.Error.WriteLine(e.Message); return 1; }
    }

    static List<Limit> Save(List<Limit> incoming)
    {
        using var mutex = new Mutex(false, "AiBar.ClaudeFile");
        try { mutex.WaitOne(3000); } catch (AbandonedMutexException) { }
        try
        {
            var file = Path.Combine(Store.UsageDir, "claude.json");
            var old = Store.Read(file)?.Limits ?? [];
            var merged = Windows.Select(w => Newest(
                old.Find(l => l.Label == w.Label), incoming.Find(l => l.Label == w.Label))).OfType<Limit>().ToList();
            Store.Write(file, new("Claude", "#D97757", DateTimeOffset.UtcNow.ToUnixTimeSeconds(), merged));
            return merged;
        }
        finally { mutex.ReleaseMutex(); }
    }

    // Uma sessão parada pode reenviar números antigos. Dentro do mesmo período o uso só cresce,
    // então vale o maior; entre períodos diferentes, vale o que termina depois.
    static Limit? Newest(Limit? a, Limit? b)
    {
        if (a is null || b is null) return a ?? b;
        if (Math.Abs(a.ResetsAt - b.ResetsAt) > 600) return a.ResetsAt > b.ResetsAt ? a : b;
        return a.UsedPercent > b.UsedPercent ? a : b;
    }
}

/// <summary>Liga/desliga a captura em ~/.claude/settings.json.</summary>
public static class ClaudeSetup
{
    static readonly string Dir = Environment.GetEnvironmentVariable("CLAUDE_CONFIG_DIR")
        ?? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".claude");
    static readonly string File_ = Path.Combine(Dir, "settings.json");

    static JsonObject Load() => File.Exists(File_)
        ? JsonNode.Parse(File.ReadAllText(File_)) as JsonObject ?? throw new InvalidDataException("settings.json inválido")
        : [];

    static bool IsOurs(JsonObject s) => (s["statusLine"] as JsonObject)?["command"]?.ToString()
        .Contains("AiBar.exe", StringComparison.OrdinalIgnoreCase) == true;

    public static bool Connected { get { try { return IsOurs(Load()); } catch { return false; } } }

    public static void Connect()
    {
        var s = Load();
        if (s["statusLine"] is not null && !IsOurs(s))
            throw new InvalidOperationException("Você já tem uma status line configurada no Claude Code. Não vou sobrescrevê-la.");
        // Barras normais: o Git Bash engole as invertidas.
        var exe = Environment.ProcessPath!.Replace('\\', '/');
        if (exe.Contains(' ')) exe = $"\"{exe}\"";
        s["statusLine"] = new JsonObject { ["type"] = "command", ["command"] = exe + " --capture" };
        Save(s);
    }

    public static void Disconnect()
    {
        var s = Load();
        if (IsOurs(s)) { s.Remove("statusLine"); Save(s); }
    }

    static void Save(JsonObject s)
    {
        Directory.CreateDirectory(Dir);
        if (File.Exists(File_)) File.Copy(File_, File_ + ".aibar-bak", true);
        File.WriteAllText(File_, s.ToJsonString(new JsonSerializerOptions
        { WriteIndented = true, Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping }));
    }
}
