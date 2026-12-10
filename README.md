# WinControlled

Configurador de controles para Windows, escrito em Rust, com interface em
[GPUI](https://gpui.rs). A ideia é remapear botões, gerenciar perfis e ajustar
gatilhos e analógicos, começando pelo 8BitDo Ultimate 2.4G.

> Início de desenvolvimento: os controles são listados, mas nada é lido deles nem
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

## Instalador

O instalador (`WinControlled-setup.exe`) é um assistente no mesmo estilo do app,
com tema do sistema e inglês ou português. Instala para o usuário atual, sem
administrador, em `%LOCALAPPDATA%\Programs\WinControlled`, com atalho no menu
Iniciar e opções de atalho na área de trabalho e início com o Windows. Uma instalação
com o nome antigo (Win-Controlled) é substituída, e as configurações vêm junto.
Rodar uma
versão nova atualiza e mantém as configurações; há reparar e desinstalar.

Gerar o instalador completo (compila em release e leva alguns minutos). Saída:
`target\release\WinControlled-setup.exe`:

```powershell
.\scripts\build-setup.ps1
```

Um `cargo build` comum gera um instalador sem o app, que se recusa a instalar.

Gerar de novo o ícone (provisório), depois de mudar o SVG em
`crates/wc-app/resources`:

```powershell
cargo run -p wc-app --example make_icon
```

## O que há hoje

- Tela Controles: lista com busca dos controles ligados, o nome e a conexão
  (Bluetooth, dongle ou cabo). A lista se atualiza quando um dispositivo entra
  ou sai, e há um botão para atualizar. O Windows não diferencia um receptor de
  um cabo: isso é deduzido do modelo e do nome do aparelho.
- Silenciar um controle o desativa no Windows (pede administrador), para acabar
  com comandos duplicados em jogos e apps. Vale até ser reativado, mesmo com o
  app fechado, e a lista o marca com o selo "Silenciado".
- Detalhes do controle escolhido: ID, fabricante, modelo, revisão e quantidade de
  botões e eixos, com teste ao vivo de analógicos, gatilhos, direcional e botões.
- O teste desenha um controle padrão; botões além dele aparecem abaixo, e os
  ajustes de analógicos e gatilhos ficam numa seção separada.
- Um ponto em cada controle da lista fica verde enquanto ele recebe comandos.
- Os perfis são numerados e podem ser reordenados arrastando no modal.
- Perfis exportados e importados por controle (importar só acrescenta) e
  copiados de um controle para outro; em Configurações, backup de todas as
  configurações e perfis (importar substitui, após confirmação).
- Zona morta e alcance dos analógicos (barras em pé ao lado de cada um) e mínimo
  e máximo dos gatilhos, com pontos arrastáveis no próprio teste (dois cliques os
  restauram). **Aplicar** usa os valores sem salvar, até cancelar, trocar de perfil
  ou fechar o app; **Salvar e Aplicar** os grava no perfil. São
  até 10 perfis por controle (o Padrão e mais nove), que podem ser
  renomeados, copiados, restaurados e excluídos. **Por enquanto os valores só
  valem no teste ao vivo**: nada é gravado no controle nem muda nos jogos.
- **HUB** para controlar o PC com o controle: painel sobre o monitor, teclado
  virtual que digita no programa em primeiro plano e um cursor movido pelo
  analógico direito (RT clica e arrasta, LT é o botão direito).
  Segurar LT combina teclas (Ctrl + C), sem clicar com o botão direito, e as
  teclas do atalho ficam marcadas com a ordem. O teclado mostra o que foi
  digitado, acende as teclas e dá um toque de
  vibração, que pode ser desligado por controle na tela Controles. Atalhos primário e secundário (teclado ou controle) em
  Configurações › Atalhos; por padrão Guide, Guide + LT e Guide + RT. Enquanto o
  HUB ou o teclado estão abertos, o teclado físico fica retido (Esc fecha).
- Com o HUB aberto, ele toma o foco para o jogo atrás não receber o controle, e o
  devolve ao fechar, depois que os botões são soltos. Com o teclado virtual
  aberto o foco volta ao programa, que precisa dele para receber o texto. Jogos
  que leem o controle mesmo sem foco continuam recebendo.
- Controle de TV, para usar o PC do sofá: o analógico esquerdo rola, o
  direcional vira as setas do teclado e o cursor aparece ao mover o analógico
  direito, sumindo 3 segundos depois de parar (RT e LT clicam enquanto ele está
  na tela). Ligar fecha o HUB; com o HUB ou o teclado abertos o modo fica em
  pausa. Não é lembrado depois de fechar o app. A velocidade da rolagem (25% a
  250%) fica em Configurações › Hub ou na subopção Preferências do botão, no HUB.
- As opções do HUB são teclado, cursor, Controle de TV, capturar tela,
  Configurações e fechar. Configurações abre um painel com as opções do Hub
  (colunas, velocidade da rolagem, sugestões recentes e volume sem app em foco),
  tudo pelo controle. Duas têm subopção logo abaixo:
  Preferências, no Controle de TV, e Atalhos, em Configurações (lista e edição
  pelo controle: A grava, X limpa, B fecha).
- A captura esconde o HUB, salva um PNG do monitor em `Imagens\WinControlled`
  (pasta editável em Configurações › Armazenamento) e aparece na tela Prints de Tela.
- A tela carrega as miniaturas em blocos e só enquanto está aberta, filtra por
  hoje, ontem, semana e mês, e tem um visualizador com zoom pela roda, arrasto e
  setas laterais.
- No HUB sem o teclado, LB e RB vão direto às ações do alto.
- À direita do HUB, um mixer com o volume geral e o dos programas com som: das
  ações do alto, vá para a direita além da última; cima e baixo escolhem, A
  libera o ajuste pelos lados e B conclui. O `Print Screen` passa pelo HUB, para
  capturá-lo com outros programas.
- O HUB mostra as janelas abertas numa grade, como o Alt+Tab, com miniaturas; A
  ou um clique leva à janela; X abre as opções (abrir, fechar ou finalizar a
  tarefa, com confirmação). A janela em foco tem um selo verde. O máximo de colunas (padrão 3) fica em
  Configurações › Hub.
- Start dá Enter no teclado virtual, que oferece até 25 sugestões recentes (palavras e combinações),
  com opção em Configurações › Hub. Ficam no `settings.toml`, sem criptografia, e
  não entram no backup.
- Atalhos sem padrão para abrir o HUB nas janelas ou no mixer, volume geral e do
  app em foco (com um cartão que some sozinho), fechar o app em foco (duas vezes
  finaliza) e alternar com o anterior.
- Em Configurações › Atalhos, um interruptor para a opção do Windows que abre a
  Xbox Game Bar pelo botão do controle. Enquanto ligada, um aviso discreto no
  topo oferece desativá-la ou desconsiderar.
- Configurações em duas colunas: à esquerda a busca e as seções App e Atalhos
  (esta ainda vazia).
- Em App: iniciar automaticamente com o Windows, iniciar minimizado, minimizar
  para a bandeja, tipo de navegação (lateral ou superior) e comportamento ao
  fechar.
- Tela Backups: lista com busca e cadastro com nome, pastas e arquivos, destinos,
  tamanho e prazo estimado, intervalos prontos e cron, espaço ocupado em cada
  destino e cópia manual. Um backup salvo pode ser ativado, desativado ou
  excluído, com a opção de apagar as cópias. Itens de mesmo nome ganham um
  codinome (`sims-saves`), que pode ser levado às cópias antigas, e cada cópia
  traz um `origens.txt` com o caminho de cada item. As cópias rodam no intervalo
  enquanto o app está aberto (também na bandeja); horários perdidos não são
  repostos. A pasta padrão fica em Configurações › Armazenamento, e os cadastros
  em `%APPDATA%\WinControlled\backups.toml`.
- Tema claro, escuro ou do sistema, e inglês ou português, pelos botões da barra
  de título.
- Ícone na bandeja: um clique abre a janela; o botão direito abre o menu.
- Uma única cópia aberta por vez.

As preferências são salvas em `%APPDATA%\WinControlled\settings.toml`, e as
falhas em `WinControlled.log`, na mesma pasta.

Estrutura e decisões: [ARCHITECTURE.md](ARCHITECTURE.md).
