#pragma warning disable WPF0001 // ThemeMode ainda é marcado como experimental no .NET 10
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace AiBar;

public class SettingsWindow : Window
{
    readonly Action _changed;
    readonly StackPanel _body = new() { Margin = new(24, 16, 24, 24) };

    public SettingsWindow(Action changed)
    {
        ThemeMode = ThemeMode.System;
        Title = "Configurações do AiBar";
        Icon = Views.Logos["Claude"];
        Width = 440;
        SizeToContent = SizeToContent.Height;
        ResizeMode = ResizeMode.CanMinimize;
        WindowStartupLocation = WindowStartupLocation.CenterScreen;
        Content = _body;
        _changed = changed;
        Build();
    }

    public void Build()
    {
        var s = Settings.Current;
        var changed = _changed;
        _body.Children.Clear();

        Header("IAs na barra");
        foreach (var name in Views.Logos.Keys.Union(Store.ReadAll().Select(u => u.Name)))
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal };
            if (Views.Logos.TryGetValue(name, out var logo))
                row.Children.Add(new Image { Source = logo, Width = 20, Height = 20, Margin = new(4, 0, 10, 0) });
            row.Children.Add(new TextBlock { Text = name, VerticalAlignment = VerticalAlignment.Center });
            Check(row, name, s.Shows(name), on => { s.Show(name, on); changed(); });
        }

        Header("Exibição");
        Radio("modo", "Simples: só a sessão (5 horas)", !s.Advanced, () => { s.Advanced = false; s.Save(); changed(); });
        Radio("modo", "Avançada: sessão e limite semanal", s.Advanced, () => { s.Advanced = true; s.Save(); changed(); });

        Header("Cartões");
        Radio("cartoes", "Juntos, em um só cartão", !s.Separate, () => { s.Separate = false; s.Save(); changed(); });
        Radio("cartoes", "Separados: cada IA pode ser movida sozinha", s.Separate, () => { s.Separate = true; s.Save(); changed(); });

        Header("Posição");
        void Position(string text, Placement p) =>
            Radio("posicao", text, s.Position == p, () => { s.Position = p; s.Save(); changed(); });
        Position("Automática: do lado dos ícones com mais espaço", Placement.Auto);
        Position("Ao lado do relógio", Placement.Clock);
        Position("Onde eu soltar: à esquerda ou à direita dos ícones", Placement.Manual);

        Header("Geral");
        Check("Iniciar com o Windows", "Iniciar com o Windows", Startup.Enabled, on => Startup.Enabled = on);
        Check("Receber o uso do Claude Code", "Receber o uso do Claude Code", ClaudeSetup.Connected, on =>
        { if (on) ClaudeSetup.Connect(); else ClaudeSetup.Disconnect(); changed(); });
    }

    void Header(string text) => _body.Children.Add(new TextBlock
    { Text = text, FontSize = 15, FontWeight = FontWeights.SemiBold, Margin = new(0, _body.Children.Count > 0 ? 18 : 0, 0, 6) });

    void Check(object content, string name, bool on, Action<bool> set)
    {
        var box = new CheckBox { Content = content, IsChecked = on, Margin = new(0, 2, 0, 2) };
        AutomationProperties.SetName(box, name);
        // Checked/Unchecked, e não Click: leitores de tela alternam a caixa sem gerar clique.
        var reverting = false;
        void Apply(object o, RoutedEventArgs a)
        {
            if (reverting) return;
            try { set(box.IsChecked == true); }
            catch (Exception e)
            {
                reverting = true;
                box.IsChecked = !box.IsChecked;
                reverting = false;
                MessageBox.Show(this, e.Message, "AiBar", MessageBoxButton.OK, MessageBoxImage.Warning);
            }
        }
        box.Checked += Apply;
        box.Unchecked += Apply;
        _body.Children.Add(box);
    }

    void Radio(string group, string text, bool on, Action set)
    {
        var r = new RadioButton { Content = text, IsChecked = on, GroupName = group, Margin = new(0, 2, 0, 2) };
        r.Checked += (_, _) => set();
        _body.Children.Add(r);
    }
}
