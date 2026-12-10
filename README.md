<div align="center">

<img src="docs/banner.svg" alt="WinControlled: controle o seu PC com Windows direto do sofá" width="100%">

<br>

[![Baixar para Windows](https://img.shields.io/badge/⬇_Baixar_para_Windows-2f5fd0?style=for-the-badge)](https://github.com/davi22gm/win-controlled/releases/latest)

[![Versão](https://img.shields.io/github/v/release/davi22gm/win-controlled?label=vers%C3%A3o&color=8aadf4)](https://github.com/davi22gm/win-controlled/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/davi22gm/win-controlled/total?color=8aadf4)](https://github.com/davi22gm/win-controlled/releases)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4)
![Rust](https://img.shields.io/badge/feito_com-Rust-dea584?logo=rust&logoColor=white)

**[Recursos](#-recursos)** · **[Instalação](#-instalação)** · **[Como usar](#-como-usar)** · **[Compilar](#-compilar-do-código-fonte)**

</div>

---

O **WinControlled** transforma o seu controle num controle remoto do computador:
abra um painel por cima de qualquer coisa, troque de janela, digite, ajuste o
volume e navegue na internet sem encostar no mouse. Escrito em Rust, com
interface em [GPUI](https://gpui.rs), leve e sem depender de programas de
terceiros.

## ✨ Recursos

<table>
<tr>
<td width="50%" valign="top">

### 🎛️ HUB
Um painel por cima de tudo, aberto pelo botão **Guide**:

- Janelas abertas numa grade, com miniaturas, como o Alt+Tab
- Fechar ou finalizar um programa
- Mixer com o volume geral e o de cada app
- Captura de tela
- Configurações e atalhos editados pelo próprio controle

</td>
<td width="50%" valign="top">

### 📺 Controle de TV
Para assistir e navegar do sofá:

- Analógico esquerdo **rola a página**, com velocidade ajustável
- Direcional funciona como as **setas do teclado**
- O cursor **aparece ao mover** o analógico direito e some sozinho
- RT clica, LT é o botão direito

</td>
</tr>
<tr>
<td width="50%" valign="top">

### ⌨️ Teclado e cursor
- Teclado virtual que digita no programa em foco
- Combinações como <kbd>Ctrl</kbd> + <kbd>C</kbd> segurando LT
- Sugestões recentes de palavras e atalhos
- Cursor movido pelo analógico, com clique e arrasto
- Vibração ao digitar

</td>
<td width="50%" valign="top">

### 🕹️ Controles
- Lista dos controles ligados e o tipo de conexão
- Teste ao vivo de analógicos, gatilhos e botões
- Até 10 perfis por controle, com zona morta e alcance
- **Silenciar** um controle para acabar com comandos duplicados

</td>
</tr>
<tr>
<td width="50%" valign="top">

### 💾 Backups
- Copie pastas e arquivos para um ou mais destinos
- Intervalos prontos ou expressão cron
- Estimativa de tamanho e espaço ocupado

</td>
<td width="50%" valign="top">

### 🎨 Do seu jeito
- Tema claro, escuro ou do sistema
- Português e inglês
- Atalhos pelo controle ou pelo teclado
- Fica na bandeja e pode iniciar com o Windows

</td>
</tr>
</table>

> [!NOTE]
> Os perfis de analógicos e gatilhos por enquanto valem só no teste ao vivo: nada
> é gravado no controle nem muda nos jogos. O remapeamento de botões está nos
> planos.

## 📦 Instalação

1. Baixe o `WinControlled-setup.exe` na [última versão](https://github.com/davi22gm/win-controlled/releases/latest).
2. Execute e siga o assistente. Não precisa de administrador.
3. Ligue o controle e aperte **Guide**.

> [!TIP]
> O instalador ainda não é assinado digitalmente, então o Windows pode mostrar o
> aviso do SmartScreen. Clique em **Mais informações → Executar assim mesmo**.

Rodar uma versão nova atualiza o app e mantém suas configurações.

## 🎮 Como usar

### Atalhos padrão

| No controle | O que faz |
| :-- | :-- |
| <kbd>Guide</kbd> | Abre e fecha o HUB |
| <kbd>Guide</kbd> + <kbd>LT</kbd> | Teclado virtual |
| <kbd>Guide</kbd> + <kbd>RT</kbd> | Cursor |

Há ainda atalhos para volume, alternar de programa, fechar o app em foco e abrir
o HUB direto nas janelas ou no mixer. Eles começam sem tecla: defina em
**Configurações → Atalhos**.

### Dentro do HUB

| Botão | O que faz |
| :-- | :-- |
| Direcional / analógico esquerdo | Navegar |
| <kbd>A</kbd> | Escolher |
| <kbd>B</kbd> | Voltar ou fechar |
| <kbd>X</kbd> | Opções da janela marcada |
| <kbd>LB</kbd> / <kbd>RB</kbd> | Ir direto às ações do alto |

> [!IMPORTANT]
> Com o HUB aberto, ele toma o foco para o jogo atrás não receber os botões.
> Com o teclado virtual aberto o foco volta ao programa, e alguns jogos leem o
> controle mesmo sem foco.

## 🔒 Seus dados

Tudo fica no seu computador, em `%APPDATA%\WinControlled`. As sugestões recentes
do teclado virtual são salvas **sem criptografia**, inclusive o que for senha;
você pode desligá-las nas configurações.

## 🛠️ Compilar do código-fonte

Requisitos: Windows 10 ou 11, [Rust](https://rustup.rs) (a versão está em
`rust-toolchain.toml`) e Visual Studio 2022 com a carga *Desenvolvimento para
desktop com C++* e o Windows SDK.

```powershell
cargo run
```

```powershell
cargo test --workspace
```

Gerar o instalador, em `target\release\WinControlled-setup.exe`:

```powershell
.\scripts\build-setup.ps1
```

<details>
<summary>Gerar o ícone de novo</summary>

Depois de mudar o SVG em `crates/wc-app/resources`:

```powershell
cargo run -p wc-app --example make_icon
```

</details>

Estrutura e decisões do projeto: [ARCHITECTURE.md](ARCHITECTURE.md).
