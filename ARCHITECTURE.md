# Arquitetura do WinControlled

## Princípios

1. **Sem aplicativos de terceiros.** A comunicação com o controle será do próprio app.
2. **Só entra o que é usado:** nenhum redesenho sem mudança e nenhuma
   dependência sem uso.
3. **Dependências em um único sentido.** O domínio não conhece a UI nem o
   sistema operacional.
4. **Erros visíveis.** Falhas são registradas com `wc_core::log!`.

## Estrutura

```text
win-controlled/
└─ crates/
   ├─ wc-core/  domínio puro: preferências, persistência, traits Autostart e Tray
   ├─ wc-ui/    interface GPUI: shell, páginas, componentes, tema, idiomas
   └─ wc-app/   executável `WinControlled`: bandeja, instância única, autostart, ícone
```

`wc-app` liga os demais; `wc-ui` depende só de `wc-core`. A base veio
do Fluxen, como código independente.

`gpui-pre` e `gpui-pre-platform` são fixados em `=0.3.14` (publicações da equipe
do GPUI Kit, não da Zed Industries). Para atualizar, suba junto o `channel` em
`rust-toolchain.toml`.

## Interface

- `Settings` é um global do GPUI; toda alteração passa por ele, que agenda a
  gravação e redesenha.
- `Shell` desenha a barra de título, a navegação e a página atual. Não há
  atalhos de navegação; só o `Esc`, que fecha menus.
- Componentes recebem a `Palette` de `theme.rs` e não usam cores literais.
- Cada idioma é uma constante de `Strings`: tradução faltando não compila.
- Nova página: variante em `Page` e em `PagePreference`, e item nas duas
  navegações em `shell/navigation.rs`.
- Nova seção de configurações: variante em `Section` (`pages/settings.rs`). A
  busca percorre o título e os textos de `Section::contents`.

## Sistema

- **Controles:** interfaces HID de joystick ou gamepad (`wc-app/src/controllers.rs`),
  abertas sem leitura nem escrita. A conexão é deduzida em
  `wc-core/src/controller.rs`; um receptor novo que apareça como cabo entra em
  `DONGLES`. Chegadas e saídas vêm de `CM_Register_Notification`.
- **Teste ao vivo:** `wc-app/src/input.rs`, só leitura. Controles de Xbox pela
  interface XUSB de cada aparelho (não documentada; formato do OpenXInput), que
  separa os gatilhos; os demais pelos relatórios HID. Todos os controles ativos
  são lidos enquanto a página está na tela; cada um é fechado quando a página ou a janela sai da tela e antes de silenciar.
- **Perfis:** `wc-core/src/profile.rs`, guardados em `controller_profiles` pelo
  identificador do controle. `Config::apply` ajusta uma leitura; hoje só o teste
  ao vivo o usa. Os perfis são locais; gravar no controle ficou para o futuro.
- **Exportação:** `wc-core/src/backup.rs`, TOML marcado com a chave
  `win_controlled`. Importar configurações mantém a janela e os controles
  silenciados; a inicialização com o Windows não faz parte do arquivo.
- **HUB:** `wc-ui/src/hub` decide e desenha; `wc-app/src/hub.rs` lê todos os
  controles em segundo plano, observa o teclado por um gancho de baixo nível,
  digita com `SendInput` e prepara janelas que não tomam o foco. A exceção é o
  HUB sem o teclado, que o toma para o jogo ignorar o controle (sem driver não há
  como retê-lo); `foreground()` continua respondendo o programa de antes. O cursor do
  controle substitui a seta do Windows (`SetSystemCursor`, restaurada ao desligar,
  sair ou abrir o app) e anda numa thread própria (`wc-app/src/cursor.rs`). Um atalho é
  reconhecido ao soltar a primeira tecla (`wc-core/src/hub.rs`).
- **Peso em segundo plano:** com o HUB fechado, os de Xbox são lidos só pelo
  XInput, a 60 Hz, só os botões acordam a interface, o gancho de teclado repassa
  apenas as teclas de atalhos e os controles só são procurados quando um
  dispositivo muda. A tela Controles para de ler sem o foco.
- **Silenciar:** `pnputil /disable-device` no aparelho inteiro, elevado só nessa
  hora. O Windows para de listá-lo, então o app o guarda em
  `silenced_controllers` e confirma o estado antes de mostrá-lo. Sem driver de
  terceiros; a desvantagem é que o próprio app também deixa de ler o controle
  enquanto ele está silenciado.
- **Utilidades:** `wc-core/src/utilities.rs` decide e mexe nas pastas; `wc-app/src/utilities.rs`
  liga ao Windows. Áudio e rede rodam um único `cmd.exe` elevado (serviços de áudio;
  `ipconfig`, `netsh`), com o código de saída dos passos obrigatórios. O cache é medido e
  limpo sem seguir atalhos; as pastas do usuário são limpas pelo app e só o que sobra nas do
  sistema (Prefetch, Temp do Windows, Windows Update) vai para uma permissão de
  administrador. A pasta do Windows vem de `GetSystemWindowsDirectoryW`, nunca do ambiente.
- **Backups:** `wc-core/src/backups` (veio do Backup-E) cadastra, agenda (cron), mede e
  copia; a hora local vem de `wc-app/src/clock.rs`. Cadastros em `backups.toml` e espaço
  ocupado em `usage.toml`, ao lado das preferências. Cada cópia vai para
  `destino\nome\aaaa-mm-dd-hh-mm-ss` (com `m` se manual), montada em uma pasta `.partial`.
  O nome de cada item na cópia sai de `backups/names.rs` (`codinome-nome`, ou numerado);
  renomear nas cópias antigas só vale para item cujo nome antigo era só dele, e nunca
  sobrescreve.
  A página (`wc-ui/src/pages/backups`) é criada na abertura e roda o intervalo enquanto o
  app está aberto, também na bandeja; horários perdidos não são repostos. Backups
  diferentes copiam ao mesmo tempo.
- **Preferências:** `%APPDATA%\WinControlled\settings.toml`, ou o diretório em
  `WIN_CONTROLLED_CONFIG_DIR`. Gravação atômica em thread própria.
- **Iniciar com o Windows:** valor `WinControlled` em
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, com `--autostart`. Não é
  gravado nas preferências: quem manda é o Windows.
- **Bandeja:** `Shell_NotifyIconW` em thread própria. Sem o ícone, a janela nunca
  é escondida.
- **Instância única:** evento nomeado `Local\WinControlled.Open`.
- `unsafe` é negado no workspace; as exceções têm a justificativa no local.

## Planejado

| Item | Observação |
| --- | --- |
| Perfil nativo do 8BitDo | Futuro. Hoje os perfis são locais do app. |
| Remapeamento e vibração | Futuro. |
| Atalhos | A seção existe em Configurações, sem lógica. |
