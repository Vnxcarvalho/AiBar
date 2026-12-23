<div align="center">

<img src="Assets/logo.png" alt="AiBar" width="320">

**O uso dos limites das suas IAs, direto na barra de tarefas do Windows 11.**

[![Baixar o AiBar para Windows](https://img.shields.io/badge/Baixar_para_Windows-AiBar.exe-7C3AED?style=for-the-badge)](https://github.com/Vnxcarvalho/AiBar/releases/latest/download/AiBar.exe)

[![Versão](https://img.shields.io/github/v/release/Vnxcarvalho/AiBar?label=vers%C3%A3o&color=7C3AED)](https://github.com/Vnxcarvalho/AiBar/releases/latest)

Um arquivo só, com menos de 1 MB, sem instalador · [Todas as versões](https://github.com/Vnxcarvalho/AiBar/releases)

</div>

O AiBar mostra quanto você já usou dos limites do **Claude** e do **Antigravity**, e quando cada um renova.

## Instalar

1. [Baixe o `AiBar.exe`](https://github.com/Vnxcarvalho/AiBar/releases/latest/download/AiBar.exe) (Windows 11 de 64 bits) e guarde-o em uma pasta fixa, como `C:\AiBar`.
2. Abra-o. Como não tem assinatura digital, o Windows pode mostrar um aviso.
3. Nas configurações, escolha o que mostrar:
   - **Claude**: marque "Receber o uso do Claude Code". Isso altera a status line do Claude Code.
   - **Antigravity**: tenha a CLI `agy` 1.5.22 ou mais nova, já com login feito.

Depois disso, o AiBar se atualiza sozinho.

## Usar

| Para | Faça |
| --- | --- |
| Ver os detalhes e quando cada limite renova | Passe o mouse sobre o cartão |
| Mudar o lado ou a ordem | Arraste o cartão; ele encosta no grupo de ícones |
| Encerrar o AiBar | Botão direito no cartão > "Sair", ou "Encerrar o AiBar" nas configurações |
| Abrir as configurações | Clique com o botão direito no cartão ou abra o `AiBar.exe` de novo |

Nas configurações também dá para juntar ou separar os cartões, mostrar só a sessão ou também o limite semanal,
e iniciar com o Windows.

## De onde vêm os dados

- **Claude**: o Claude Code envia os limites pela status line (`AiBar.exe --capture`). Nenhum token é lido.
  Também dá para ligar e desligar com `AiBar.exe --connect` e `AiBar.exe --disconnect`.
- **Antigravity**: a cada 5 minutos o AiBar roda `agy usage --json`, da CLI oficial, que usa o login da própria CLI.
- **Outras IAs**: grave um `.json` em `%LOCALAPPDATA%\AiBar\usage` e ele aparece na barra:

  ```json
  {
    "name": "Outra",
    "color": "#4285F4",
    "updatedAt": 1797980243,
    "limits": [{ "label": "5h", "usedPercent": 30, "resetsAt": 1798006042 }]
  }
  ```

## Atualizações

O AiBar consulta a última release deste repositório ao abrir e a cada 6 horas. Se houver versão nova, um card aparece acima
da barra de tarefas, com "Atualizar agora" e "Depois" (avisa de novo em 6 horas).

- Com "Atualizar o AiBar sozinho" ligado, a versão nova é instalada cerca de 1 minuto depois do aviso.
- Desligado, o AiBar só avisa: nada é baixado até você clicar em "Atualizar agora".

Antes de trocar o arquivo, ele confere o SHA-256 informado pelo GitHub. Se a versão nova não abrir, volta para a anterior.

## Problemas

Os erros ficam em `erro.txt` e `antigravity-erro.txt`, em `%LOCALAPPDATA%\AiBar`.

## Desenvolver

Você precisa do Rust (MSVC) e das Build Tools do Visual Studio com C++ e o SDK do Windows.

```powershell
cargo run              # compila e abre
cargo test             # testes
cargo build --release  # gera target\release\AiBar.exe
```

Só uma instância roda por vez: feche o AiBar aberto antes do `cargo run`.

**Para publicar uma versão**: mude `version` no `Cargo.toml`, rode `cargo build` (atualiza o `Cargo.lock`) e envie para a
`main`. O GitHub compila, testa e publica.

---

As logos do Claude e do Antigravity são marcas dos seus donos. Este projeto não é oficial.
