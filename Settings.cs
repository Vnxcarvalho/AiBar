using System.IO;
using System.Text.Json;
using Microsoft.Win32;

namespace AiBar;

public enum Placement { Auto, Clock, Manual }

/// <summary>Preferências, gravadas em Store.Root/settings.json.</summary>
public class Settings
{
    static readonly string FilePath = Path.Combine(Store.Root, "settings.json");
    public static Settings Current { get; } = Load();

    public List<string> Hidden { get; set; } = [];
    public bool Separate { get; set; }
    /// <summary>Avançada: sessão e semana na barra. Simples: só a sessão.</summary>
    public bool Advanced { get; set; } = true;

    /// <summary>Auto: lado dos ícones com mais espaço. Clock: ao lado do relógio. Manual: lado e ordem em que foram soltos.</summary>
    public Placement Position { get; set; }
    /// <summary>Cartões arrastados para cada lado dos ícones, na ordem da tela.</summary>
    public List<string> LeftOfIcons { get; set; } = [];
    public List<string> RightOfIcons { get; set; } = [];

    public bool Shows(string name) => !Hidden.Contains(name);

    public void Show(string name, bool on)
    {
        // Lista nova em vez de alterar: a consulta ao Antigravity lê de outra thread.
        Hidden = on ? Hidden.Where(h => h != name).ToList() : Hidden.Append(name).Distinct().ToList();
        Save();
    }

    public void Save()
    {
        Directory.CreateDirectory(Store.Root);
        File.WriteAllText(FilePath, JsonSerializer.Serialize(this, new JsonSerializerOptions { WriteIndented = true }));
    }

    static Settings Load()
    {
        try
        {
            var s = JsonSerializer.Deserialize<Settings>(File.ReadAllText(FilePath)) ?? new();
            s.Hidden ??= [];
            s.LeftOfIcons ??= [];
            s.RightOfIcons ??= [];
            return s;
        }
        catch (Exception e) when (e is IOException or JsonException or UnauthorizedAccessException) { return new(); }
    }
}

static class Startup
{
    const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";

    public static bool Enabled
    {
        get { using var k = Registry.CurrentUser.OpenSubKey(RunKey); return k?.GetValue("AiBar") is not null; }
        set
        {
            using var k = Registry.CurrentUser.CreateSubKey(RunKey);
            // --startup: abre só o cartão, sem a janela de configurações.
            if (value) k.SetValue("AiBar", $"\"{Environment.ProcessPath}\" --startup"); else k.DeleteValue("AiBar", false);
        }
    }
}
