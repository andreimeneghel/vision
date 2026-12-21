<div align="center">

<img src="docs/logo.png" alt="Logo do Vision" width="104">

# Vision

**Um dock no estilo do macOS para Windows e Linux, com uma Dynamic Island no topo.**

O dock substitui a barra de tarefas: seus apps com os ícones reais, widgets de música, clima,
calendário e uso do sistema, e ele se esconde até você precisar. A ilha no topo mostra a
música tocando, um timer ou o que o Claude Code está fazendo.

[English](README.md) · **Português**

[![Baixar](https://img.shields.io/github/v/release/andreimeneghel/vision?label=baixar&color=0A84FF)](https://github.com/andreimeneghel/vision/releases/latest)
[![CI](https://github.com/andreimeneghel/vision/actions/workflows/ci.yml/badge.svg)](https://github.com/andreimeneghel/vision/actions/workflows/ci.yml)
![Windows 10 e 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4)
![Ubuntu](https://img.shields.io/badge/Ubuntu-24.04%2B-E95420)
[![Licença: MIT](https://img.shields.io/badge/licen%C3%A7a-MIT-lightgrey.svg)](LICENSE)
[![Me pague um café](https://img.shields.io/badge/Buy%20me%20a%20coffee-FFDD00?logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/andreimeneghel)

<br>

<img src="docs/screenshots/pt-BR/dock-dark.png" alt="O dock com apps e widgets" width="100%">

<img src="docs/screenshots/pt-BR/island-home.png" alt="A ilha aberta na aba Início" width="560">

</div>

## Recursos

### O dock

Ele fica no lugar da barra de tarefas do Windows (ou por cima do dock do Ubuntu):

- os ícones reais do sistema, pontinho nos apps abertos, ícones que crescem sob o mouse;
- as bolinhas vermelhas que os apps põem no botão da barra de tarefas (mensagens não lidas do
  Slack, do Discord...), e um sino com o total da central de notificações, que abre ela (Windows);
- fixe apps por uma lista com busca de tudo que está instalado (botão direito > **Apps…**), ou
  arraste apps e arquivos; arraste ícones e widgets para organizar; clique com o botão direito
  para remover ou adicionar widgets;
- widgets de música, calendário, clima (com o céu animado), processador e memória, internet,
  uso do Claude e bandeja;
- clique no clima para ver as próximas horas e dias, ou na música ou no alto-falante para o painel de som;
- três tamanhos, e com dois monitores ele vai para a tela onde está o mouse;
- se esconde até o mouse encostar embaixo da tela, como no Mac.

### A ilha

Uma pílula preta no topo da tela:

- mostra o que o Claude Code está fazendo, um timer rodando ou a música tocando;
- mostra a música nova com os botões quando a música muda;
- abre num painel quando você passa o mouse, com abas de música, timer, uso do Claude Code,
  arquivos que você soltou nela (só um atalho: os arquivos ficam onde estão) e o que você
  copiou por último, textos e imagens, que continuam lá depois de reiniciar (a lixeira apaga);
- pode ficar fixa aberta, se esconder sozinha ou ser desligada.

**E também:** some em jogos e vídeos em tela cheia, um menu na bandeja com todas as opções,
onze temas (escuro, claro, vidro, oceano, pôr do sol, menta, rosé, e quatro com uma animação:
um gatinho andando em cima do dock, neve, pétalas de cerejeira e estrelas piscando), inglês, português, espanhol, francês, alemão e russo (mais traduções são bem-vindas, veja o
[`src/language.rs`](src/language.rs)), atualização automática e um instalador que já deixa tudo configurado.

<details>
<summary><b>Mais fotos</b></summary>
<br>

| | |
| :-: | :-: |
| <img src="docs/screenshots/pt-BR/island-new-song.png" alt="Música nova"> | <img src="docs/screenshots/pt-BR/island-claude.png" alt="Aba Claude"> |
| A música mudou | Uso e sessões do Claude Code |
| <img src="docs/screenshots/pt-BR/island-timer.png" alt="Aba Timer"> | <img src="docs/screenshots/pt-BR/island-files.png" alt="Aba Arquivos"> |
| Timer | Arquivos à mão |
| <img src="docs/screenshots/pt-BR/menu.png" alt="Menu do Vision" width="300"> | <img src="docs/screenshots/pt-BR/installer.png" alt="Instalador" width="300"> |
| O menu do Vision | O instalador |
| <img src="docs/screenshots/pt-BR/weather-panel.png" alt="Painel do clima" width="300"> | <img src="docs/screenshots/pt-BR/sound-panel.png" alt="Painel de som" width="300"> |
| Clique no clima | Clique na música ou no alto-falante |
| <img src="docs/screenshots/pt-BR/app-list.png" alt="A lista de apps instalados" width="300"> | |
| Fixe apps por uma lista (botão direito no dock > Apps…) | |

<img src="docs/screenshots/pt-BR/dock-light.png" alt="O dock com o tema claro" width="100%">
<img src="docs/screenshots/pt-BR/dock-glass.png" alt="O dock com o tema vidro" width="100%">
<img src="docs/screenshots/pt-BR/dock-ocean.png" alt="O dock com o tema oceano" width="100%">
<img src="docs/screenshots/pt-BR/dock-sunset.png" alt="O dock com o tema pôr do sol" width="100%">
<img src="docs/screenshots/pt-BR/dock-mint.png" alt="O dock com o tema menta" width="100%">
<img src="docs/screenshots/pt-BR/dock-rose.png" alt="O dock com o tema rosé" width="100%">
<img src="docs/screenshots/pt-BR/dock-kitty.png" alt="O dock com o tema gatinho: um gato anda em cima dele" width="100%">
<img src="docs/screenshots/pt-BR/dock-snow.png" alt="O dock com o tema neve" width="100%">
<img src="docs/screenshots/pt-BR/dock-sakura.png" alt="O dock com o tema sakura" width="100%">
<img src="docs/screenshots/pt-BR/dock-starry.png" alt="O dock com o tema noite estrelada" width="100%">

</details>

## Instalar

### Windows

1. Baixe o **[Vision-Setup.exe](https://github.com/andreimeneghel/vision/releases/latest)**.
2. Abra, confira as opções (já vêm do jeito que a maioria gosta) e aperte **Install**.
3. O Vision abre. Clique no ícone dele na bandeja para o menu.

Ele instala só para o seu usuário, sem pedir administrador, e aparece no Menu Iniciar e em
**Configurações > Aplicativos**, onde dá para desinstalar (suas configurações ficam
guardadas). O Vision se atualiza sozinho quando sai uma versão nova.

> Na primeira vez o Windows pode avisar sobre um editor desconhecido, porque o Vision não é
> assinado. Escolha **Mais informações > Executar assim mesmo**, ou
> [compile você mesmo](#compilar-você-mesmo).

### Linux (Ubuntu)

1. Baixe o **[Vision-linux-amd64.deb](https://github.com/andreimeneghel/vision/releases/latest/download/Vision-linux-amd64.deb)**.
2. Abra para instalar, ou rode `sudo apt install ./Vision-linux-amd64.deb`.
3. Abra o **Vision** pela lista de apps. No menu dele dá para abrir junto com o sistema e
   desligar o dock do Ubuntu enquanto o Vision está aberto.

O Vision roda como app X11, o que funciona nos dois tipos de sessão do Ubuntu. Na sessão Wayland
(a padrão), o dock lista só os apps abertos que também rodam como X11; os apps feitos para
Wayland, como Arquivos e Firefox, continuam fixados e abrem pelo dock, mas não mostram o
pontinho. No Ubuntu 24.04 dá para escolher **Ubuntu on Xorg** na tela de login (a engrenagem)
para ver todos os apps.

O botão de apps do dock abre a lista de todos os apps instalados. Quando sai uma versão nova, o
menu avisa: **Install update** pede a sua senha e instala. O que ainda não tem no
Linux: a imagem ao vivo das janelas (a lista de janelas abre igual), as bolinhas de notificação
e os painéis da bandeja do Windows (os botões da bandeja abrem as Configurações).

## Claude Code

O Vision mostra cada sessão do Claude Code (trabalhando, precisa de você, pronto), o quanto a
conversa está cheia e seus limites de 5 horas e da semana. O instalador do Windows já faz a ligação;
no Linux, o Vision faz a ligação quando abre (rode `vision disconnect-claude` para desfazer de vez). A aba
Claude da ilha tem um botão para entrar na conta ou abrir o Claude Code.

<details>
<summary>Ligar na mão</summary>
<br>

Adicione isto em `~/.claude/settings.json` (`%USERPROFILE%\.claude\settings.json` no Windows),
com o caminho do seu `vision.exe` (no Linux, `/usr/bin/vision`):

```json
{
  "hooks": {
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "\"C:/caminho/para/vision.exe\" claude-hook" }] }],
    "PreToolUse":       [{ "hooks": [{ "type": "command", "command": "\"C:/caminho/para/vision.exe\" claude-hook" }] }],
    "Notification":     [{ "hooks": [{ "type": "command", "command": "\"C:/caminho/para/vision.exe\" claude-hook" }] }],
    "Stop":             [{ "hooks": [{ "type": "command", "command": "\"C:/caminho/para/vision.exe\" claude-hook" }] }],
    "SessionEnd":       [{ "hooks": [{ "type": "command", "command": "\"C:/caminho/para/vision.exe\" claude-hook" }] }]
  },
  "statusLine": { "type": "command", "command": "\"C:/caminho/para/vision.exe\" claude-statusline" }
}
```

Os [hooks](https://code.claude.com/docs/en/hooks) avisam o que cada sessão está fazendo. A
[status line](https://code.claude.com/docs/en/statusline) é o único lugar onde o Claude Code
informa os números de uso; o Vision guarda e mostra uma linha curta como
`Opus 5.5 · context 8% · 5h 23% · week 41%`.

</details>

## Configurações e temas

Dá para mudar tudo pelo menu do Vision. A lista completa de opções, cada uma explicada, está
em [`config.example.toml`](config.example.toml) (no Linux,
[`config.example.linux.toml`](config.example.linux.toml)); a sua cópia fica em
`%APPDATA%\vision\config.toml` no Windows e em `~/.config/vision/config.toml` no Linux
(**menu do Vision > Edit settings**).

Para fazer um tema, copie [`themes/dark.toml`](themes/dark.toml) para a pasta `themes` ao lado
dela, mude as cores e escolha no menu. [`themes/glass.toml`](themes/glass.toml) e
[`themes/ocean.toml`](themes/ocean.toml) mostram os efeitos opcionais: um fundo que passa de uma
cor para outra, um brilho, uma sombra colorida e uma linha em volta da ilha; [`themes/kitty.toml`](themes/kitty.toml)
mostra as animações (`decoration`). Pull requests com temas novos são bem-vindos.

## Privacidade

Nada sobre você sai do seu computador. O clima envia só a cidade configurada ao
[Open-Meteo](https://open-meteo.com) (com `city = "auto"`, o padrão, a cidade vem primeiro da
localização do Windows, arredondada a cerca de 1 km e com o nome dado pelo
[BigDataCloud](https://www.bigdatacloud.com), ou senão do seu endereço de internet pelo
[ipwho.is](https://ipwho.is)), e o atualizador pergunta ao GitHub o número da versão mais
recente (desligue com `auto_update = false`). O histórico da área de transferência e a lista de
arquivos ficam só na memória, e os dados do Claude Code ficam em pequenos arquivos na
pasta de configurações do Vision.

## Compilar você mesmo

Você precisa do [Rust](https://rustup.rs) no Windows 10 ou 11, ou no Linux com as bibliotecas
do X11 e de fontes (no Ubuntu: `sudo apt install build-essential pkg-config libfontconfig1-dev libxkbcommon-dev`):

```sh
git clone https://github.com/andreimeneghel/vision.git
cd vision
cargo run --release
```

O código foi escrito para ser lido: o [CONTRIBUTING.md](CONTRIBUTING.md) (em inglês) explica
onde fica cada coisa, e se alguma parte for difícil de entender, isso é um bug, então abra uma
issue. Para publicar uma versão, mude o `version` no `Cargo.toml` e envie para a `main`: o
GitHub compila o `Vision-Setup.exe` e o `.deb` do Linux e publica, e as cópias em uso se atualizam sozinhas.

As imagens daqui são desenhadas pelo `vision.exe screenshots docs/screenshots` com dados de
exemplo.

## Licença

[MIT](LICENSE). O Vision não tem ligação com a Apple nem com a Anthropic.

## Apoie

Se o Vision é útil para você, dá para apoiar o desenvolvimento:

<a href="https://buymeacoffee.com/andreimeneghel"><img src="https://cdn.buymeacoffee.com/buttons/v2/default-yellow.png" alt="Me pague um café" height="48"></a>
