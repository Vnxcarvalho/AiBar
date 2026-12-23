namespace AiBar;

public readonly record struct Span(int Left, int Right) { public int Width => Right - Left; }

/// <summary>Medidas da barra, em pixels: o grupo de ícones e até onde vai o espaço livre de cada lado.</summary>
public readonly record struct Zones(Span Icons, int FreeLeft, int FreeRight)
{
    public int LeftRoom => Icons.Left - FreeLeft;
    public int RightRoom => FreeRight - Icons.Right;
    public int Middle => (Icons.Left + Icons.Right) / 2;
}

/// <summary>Contas de posição na barra de tarefas (sem interface).</summary>
static class Layout
{
    public const int Pad = 8; // respiro até os ícones e entre cartões

    /// <param name="icons">Botões do grupo de ícones (Iniciar, pesquisa, programas).</param>
    /// <param name="others">Outros botões, como o do clima.</param>
    public static Zones Measure(IEnumerable<Span> icons, IEnumerable<Span> others, int min, int max)
    {
        var list = icons.Where(b => (b.Left + b.Right) / 2 < max).ToList(); // pelo centro: a seta do relógio começa 1px antes da área dele
        // Sem ícones medidos (barra oculta), tudo fica à esquerda do relógio.
        var group = list.Count == 0 ? new Span(max, max) : new(list.Min(b => b.Left), list.Max(b => b.Right));
        var left = others.Where(o => o.Right <= group.Left).Select(o => o.Right).Append(min).Max();
        var right = others.Where(o => o.Left >= group.Right).Select(o => o.Left).Append(max).Min();
        return new(group, left, right);
    }

    /// <summary>Largura máxima de cada cartão, dividindo o espaço de um lado por igual.</summary>
    public static int RoomEach(int room, int count) => count == 0 ? 0 : (room - Pad * (count + 1)) / count;

    /// <summary>Bordas direitas dos cartões (na ordem da tela) encostados à esquerda de <paramref name="edge"/>.</summary>
    public static int[] StackLeftOf(int edge, IReadOnlyList<int> widths)
    {
        var rights = new int[widths.Count];
        for (var i = widths.Count - 1; i >= 0; i--) { rights[i] = edge - Pad; edge = rights[i] - widths[i]; }
        return rights;
    }

    /// <summary>Idem, encostados à direita de <paramref name="edge"/>.</summary>
    public static int[] StackRightOf(int edge, IReadOnlyList<int> widths)
    {
        var rights = new int[widths.Count];
        for (var i = 0; i < widths.Count; i++) edge = rights[i] = edge + Pad + widths[i];
        return rights;
    }
}
