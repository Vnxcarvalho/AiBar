# AiBar

Mostra o uso dos limites das IAs (Claude e Antigravity) sobre a barra de tarefas do Windows 11.

**[Baixar o AiBar.exe](https://github.com/Vnxcarvalho/AiBar/releases/latest)**: um arquivo só, com menos de 1 MB, sem instalador.

## Uso

- Ao abrir, aparecem as configurações: quais IAs mostrar, cartões juntos ou separados, posição e atualizações.
  Também dá para abri-las com o botão direito em um cartão.
- Arraste um cartão para mudar o lado ou a ordem; ele encosta no grupo de ícones.
- Passe o mouse para ver os detalhes e quando cada limite renova.

## De onde vêm os dados

- **Claude**: o Claude Code envia os limites pela status line (`AiBar.exe --capture`). Ligue em
  "Receber o uso do Claude Code" ou com `AiBar.exe --connect` / `--disconnect`. Nenhum token é lido.
- **Antigravity**: a cada 5 minutos o AiBar roda `agy usage --json` (CLI oficial, v1.5.22+), que usa o login da própria CLI.
- **Outras IAs**: grave um `.json` em `%LOCALAPPDATA%\AiBar\usage` e ele aparece na barra:

      { "name": "Outra", "color": "#4285F4", "updatedAt": 1797980243,
        "limits": [ { "label": "5h", "usedPercent": 30, "resetsAt": 1798006042 } ] }

Erros ficam em `erro.txt` e `antigravity-erro.txt`, em `%LOCALAPPDATA%\AiBar`.

## Atualizações

O AiBar consulta a última release deste repositório ao abrir e a cada 6 horas. Se houver versão nova, baixa, confere o
SHA-256 informado pelo GitHub, troca o arquivo no mesmo lugar e reabre. Se a versão nova não abrir, volta para a anterior.
Dá para desligar em "Atualizar o AiBar sozinho".

**Para publicar uma versão**: mude `version` no `Cargo.toml`, rode `cargo build` (atualiza o `Cargo.lock`) e envie para a
`main`. O GitHub compila, testa e publica.

## Compilar

Rust (MSVC) com as Build Tools do Visual Studio: `cargo build --release` gera `target\release\AiBar.exe`.

As logos do Claude e do Antigravity são marcas dos seus donos. Este projeto não é oficial.
