# AiBar

Mostra o uso dos limites das IAs sobre a barra de tarefas do Windows.

- Baixar pronto: [Releases](https://github.com/Vnxcarvalho/AiBar/releases/latest) (`AiBar.exe`, não precisa do .NET)
- Publicar versão: `git tag v1.0.1` e `git push origin v1.0.1`; o GitHub compila e cria a release
- Compilar: `dotnet publish -c Release -o app --self-contained false`
- Abrir: `app\AiBar.exe` (abre as configurações: quais IAs mostrar, cartões juntos ou separados;
  também pelo botão direito no cartão; arraste para mover (com cartões separados, cada um se move sozinho e
  encosta no lado dos ícones em que for solto))
- `AiBar.exe --connect` / `--disconnect`: liga/desliga a status line do Claude Code em `~/.claude/settings.json`

O Claude Code envia os limites pela status line (`--capture`) e eles são gravados em
`%LOCALAPPDATA%\AiBar\usage\claude.json`. O AiBar não lê nenhum token.

Antigravity: a cada 5 minutos o AiBar roda `agy usage --json` (CLI oficial, v1.5.22+), que consulta a rede
com o login da própria CLI. Se falhar, o motivo fica em `%LOCALAPPDATA%\AiBar\antigravity-erro.txt`.

Outras IAs: grave um `.json` na mesma pasta que ele aparece na barra:

    { "name": "Outra", "color": "#4285F4", "updatedAt": 1797980243,
      "limits": [ { "label": "5h", "usedPercent": 30, "resetsAt": 1798006042 } ] }
