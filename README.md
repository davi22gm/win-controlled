# Win-Controlled

Configurador de controles para Windows, escrito em Rust, com interface em
[GPUI](https://gpui.rs). A ideia é remapear botões, gerenciar perfis e ajustar
gatilhos e analógicos, começando pelo 8BitDo Ultimate 2.4G.

> Início de desenvolvimento: há apenas a base visual. Nenhum controle é lido ou
> alterado ainda.

## Requisitos

- Windows 10 ou 11
- [Rust](https://rustup.rs) (a versão é definida em `rust-toolchain.toml`)
- Visual Studio 2022 com a carga "Desenvolvimento para desktop com C++" e o
  Windows SDK (o build de release usa o `fxc.exe`)

## Uso

```powershell
cargo run
```

```powershell
cargo test --workspace
```

```powershell
cargo build --release
```

Gerar de novo o ícone (provisório), depois de mudar o SVG em
`crates/wc-app/resources`:

```powershell
cargo run -p wc-app --example make_icon
```

## O que há hoje

- Tela Controles, ainda vazia.
- Configurações em duas colunas: à esquerda a busca e as seções App e Atalhos
  (esta ainda vazia).
- Em App: iniciar automaticamente com o Windows, iniciar minimizado, minimizar
  para a bandeja, tipo de navegação (lateral ou superior) e comportamento ao
  fechar.
- Tema claro, escuro ou do sistema, e inglês ou português, pelos botões da barra
  de título.
- Ícone na bandeja: um clique abre a janela; o botão direito abre o menu.
- Uma única cópia aberta por vez.

As preferências são salvas em `%APPDATA%\Win-Controlled\settings.toml`, e as
falhas em `win-controlled.log`, na mesma pasta.

Estrutura e decisões: [ARCHITECTURE.md](ARCHITECTURE.md).
