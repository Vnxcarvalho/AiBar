using System.IO;
using System.Text.Json;

namespace AiBar;

/// <summary>Uma janela de limite (ex.: 5h). ResetsAt em segundos Unix.</summary>
public record Limit(string Label, double UsedPercent, long ResetsAt, string? Group = null)
{
    public bool Expired => ResetsAt > 0 && DateTimeOffset.UtcNow.ToUnixTimeSeconds() >= ResetsAt;
    public double Current => Expired ? 0 : Math.Clamp(UsedPercent, 0, 100);
}

/// <summary>Uma IA. Cada arquivo .json em Store.UsageDir vira um item na barra.</summary>
public record AiUsage(string Name, string Color, long UpdatedAt, List<Limit> Limits);

public static class Store
{
    public static readonly string Root = Path.Combine(
        Environment.GetEnvironmentVariable("AIBAR_HOME")
        ?? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "AiBar"));
    public static readonly string UsageDir = Path.Combine(Root, "usage");
    static readonly JsonSerializerOptions Json = new(JsonSerializerDefaults.Web) { WriteIndented = true };

    public static AiUsage? Read(string file)
    {
        try
        {
            var u = JsonSerializer.Deserialize<AiUsage>(File.ReadAllText(file), Json);
            return u is { Name: not null, Limits: not null } ? u : null;
        }
        catch (Exception e) when (e is IOException or JsonException or UnauthorizedAccessException) { return null; }
    }

    public static List<AiUsage> ReadAll() => Directory.Exists(UsageDir)
        ? Directory.GetFiles(UsageDir, "*.json").Order().Select(Read).OfType<AiUsage>().ToList()
        : [];

    public static void Write(string file, AiUsage usage)
    {
        Directory.CreateDirectory(UsageDir);
        var tmp = file + ".tmp";
        File.WriteAllText(tmp, JsonSerializer.Serialize(usage, Json));
        File.Move(tmp, file, true);
    }
}
