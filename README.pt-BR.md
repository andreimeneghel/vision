<div align="center">

<img src="docs/logo.png" alt="Logo do Vision" width="112">

# Vision

[English](README.md) · **Português**

**Uma Dynamic Island e um dock no estilo do macOS para o Windows, escritos em Rust.**

Música, clima, timer, área de transferência, arquivos à mão e o que o Claude Code está
fazendo, tudo a um olhar de distância. Nativo, leve, com temas e de código aberto.

[![CI](https://github.com/andreimeneghel/vision/actions/workflows/ci.yml/badge.svg)](https://github.com/andreimeneghel/vision/actions/workflows/ci.yml)
[![Última versão](https://img.shields.io/github/v/release/andreimeneghel/vision?label=baixar)](https://github.com/andreimeneghel/vision/releases/latest)
[![Licença: MIT](https://img.shields.io/badge/licen%C3%A7a-MIT-blue.svg)](LICENSE)
![Windows 10 e 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4)

<img src="docs/screenshots/island-home.png" alt="A ilha aberta na aba Início: clima, relógio, timer, uso do sistema, música tocando e uso do Claude" width="720">

<img src="docs/screenshots/dock-dark.png" alt="O dock: botão Iniciar, apps, música, calendário, clima, sistema, uso do Claude, downloads, lixeira e bandeja" width="100%">

</div>

## O que ele faz

### A ilha

Uma pílula preta no topo da tela, como um notch. Ela mostra o que o Claude Code está
fazendo, um timer rodando ou a música tocando. Passe o mouse e ela se abre num painel com
abas. Fixe para ela ficar aberta.

<img src="docs/screenshots/island-compact.png" alt="A ilha pequena mostrando o Claude Code trabalhando" width="380">

| | |
| --- | --- |
| <img src="docs/screenshots/island-home.png" alt="Aba Início"> | <img src="docs/screenshots/island-music.png" alt="Aba Música"> |
| **Início.** Clima, relógio e volume, o timer, processador, memória e internet, o que está tocando e o seu uso do Claude, tudo de uma vez. | **Música.** Capa do álbum, tocar / pausar / próxima / anterior e volume, para qualquer app que toca mídia (Spotify, navegadores, Media Player...). |
| <img src="docs/screenshots/island-claude.png" alt="Aba Claude"> | <img src="docs/screenshots/island-timer.png" alt="Aba Timer"> |
| **Claude.** Quanto dos seus limites de 5 horas e da semana já foi usado, e cada sessão do Claude Code com o quanto a conversa já está cheia. | **Timer.** De 1 a 60 minutos (25 é um pomodoro). A ilha pequena faz a contagem e toca um som no fim. |
| <img src="docs/screenshots/island-files.png" alt="Aba Arquivos"> | <img src="docs/screenshots/island-clipboard.png" alt="Aba Área de transferência"> |
| **Arquivos.** Solte arquivos na ilha para deixá-los à mão: abra, copie para colar em qualquer lugar ou mostre na pasta. | **Área de transferência.** Os últimos textos copiados; clique em um para copiar de novo. Fica só na memória, e o que os gerenciadores de senha marcam como privado nunca é guardado. |

Todas as abas também têm botões rápidos: **microfone** liga/desliga, **fixar** o painel aberto, **bloquear** o computador e o **menu do Vision**.

### O dock

- **Ícones reais do Windows**, um pontinho embaixo dos apps abertos e ícones que crescem sob o mouse.
- **Se esconde sozinho** como no macOS: desliza para baixo quando o mouse sai e volta quando
  o mouse encosta embaixo da tela (dá para desligar).
- **Arraste para organizar**, como na barra de tarefas: arraste ícones para mudar a ordem,
  arraste um app aberto para fixá-lo, arraste arquivos ou programas do Explorador de
  Arquivos para fixá-los. Clique com o botão direito num ícone para fixar, desafixar ou fechar.
- **Widgets:** música, calendário, relógio, clima, processador e memória, velocidade da
  internet, uso do Claude e uma área de bandeja com bateria, rede, volume e os ícones ocultos.
  Rede, volume e os ícones ocultos abrem **logo acima do dock**.

<img src="docs/screenshots/dock-light.png" alt="O dock com o tema claro" width="100%">

### O menu do Vision

<img src="docs/screenshots/menu.png" alt="O menu do Vision" width="300" align="right">

Clique no ícone do Vision na bandeja:

- esconder a barra de tarefas do Windows (ela não volta nem quando o mouse encosta embaixo);
- esconder o dock sozinho ou deixar ele sempre visível;
- ligar ou desligar a ilha, ou deixar ela sempre aberta;
- iniciar com o Windows;
- microfone e volume;
- trocar de tema;
- editar configurações, recarregar, sair;
- instalar atualizações.

O clique direito no ícone da bandeja abre um menu simples do Windows.

### E também

- **Some em tela cheia:** a ilha e o dock saem da frente em jogos, vídeos e apresentações.
- **Se atualiza sozinho** a partir das versões publicadas neste repositório (dá para desligar).
- **Temas:** cada cor e tamanho fica num pequeno arquivo TOML que você pode copiar e mudar.
- **Leve:** Rust nativo com [Slint](https://slint.dev). Sem navegador por dentro; cerca de
  50 MB de memória e perto de 1% de um núcleo do processador.

<br clear="right">

## Instalar

<img src="docs/screenshots/installer.png" alt="O instalador do Vision" width="320" align="right">

1. Baixe o **`Vision-Setup.exe`** da [última versão](https://github.com/andreimeneghel/vision/releases/latest).
2. Abra e escolha como quer o Vision: barra de tarefas escondida, dock que some sozinho, a
   ilha, iniciar com o Windows, status do Claude Code, tema escuro ou claro. Já vem tudo do
   jeito que a maioria gosta, então é só apertar **Install**.
3. O Vision abre. Clique no ícone dele na bandeja para o menu.

Ele instala só para o seu usuário, sem pedir administrador, aparece no Menu Iniciar e em
**Configurações > Aplicativos** (desinstale por lá; suas configurações ficam guardadas).
Abrir o instalador de novo atualiza o Vision e começa das suas escolhas atuais.

Na primeira vez, o Windows SmartScreen pode avisar sobre um editor desconhecido, porque o
programa não é assinado. Escolha **Mais informações > Executar assim mesmo**, ou compile
você mesmo (abaixo).

<br clear="right">

### Compilar do código

Você precisa do [Rust](https://rustup.rs) (estável) no Windows 10 ou 11.

```sh
git clone https://github.com/andreimeneghel/vision.git
cd vision
cargo run --release
```

## Configurações

Na primeira vez, o Vision cria `%APPDATA%\vision\config.toml`. Cada opção está explicada em
[`config.example.toml`](config.example.toml): os itens do dock e a ordem deles, a cidade do
clima, esconder a barra de tarefas, atualizações automáticas. Abra pelo **menu do Vision >
Edit settings**; o que você muda pelo menu e arrastando no dock também fica salvo lá. Se algo
estiver errado, a ilha avisa o quê.

## Integração com o Claude Code

### Status: trabalhando, precisa de você, pronto

O Claude Code avisa o que está fazendo por meio de
[hooks](https://code.claude.com/docs/en/hooks) que rodam `vision.exe claude-hook`. Adicione
isto em `%USERPROFILE%\.claude\settings.json`, com o caminho do seu `vision.exe` (com barras normais):

```json
{
  "hooks": {
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "C:/caminho/para/vision.exe claude-hook" }] }],
    "PreToolUse":       [{ "hooks": [{ "type": "command", "command": "C:/caminho/para/vision.exe claude-hook" }] }],
    "Notification":     [{ "hooks": [{ "type": "command", "command": "C:/caminho/para/vision.exe claude-hook" }] }],
    "Stop":             [{ "hooks": [{ "type": "command", "command": "C:/caminho/para/vision.exe claude-hook" }] }],
    "SessionEnd":       [{ "hooks": [{ "type": "command", "command": "C:/caminho/para/vision.exe claude-hook" }] }]
  }
}
```

### Porcentagens de uso

O Claude Code só informa o quanto cada conversa está cheia e, para assinantes Pro / Max, os
limites de 5 horas e da semana, para a sua [status line](https://code.claude.com/docs/en/statusline).
Faça do Vision a sua status line: ele guarda os números para a ilha e o dock, e mostra uma
linha curta como `Opus 5.5 · context 8% · 5h 23% · week 41%` no rodapé do Claude Code.

```json
{
  "statusLine": { "type": "command", "command": "C:/caminho/para/vision.exe claude-statusline" }
}
```

Nada sai do seu computador: tudo é gravado em pequenos arquivos em `%APPDATA%\vision`, que a
ilha lê a cada segundo.

## Temas

Os temas que vêm com o Vision estão em [`themes/`](themes). Para fazer o seu:

1. Copie `themes/dark.toml` para `%APPDATA%\vision\themes\meu-tema.toml`.
2. Mude as cores e os tamanhos (cada chave está explicada no arquivo).
3. Escolha o tema no menu do Vision.

Fez um tema bonito? Abra um pull request adicionando ele em `themes/`.

## Privacidade

- **Clima:** só o nome da cidade que você configurar é enviado ao [Open-Meteo](https://open-meteo.com) (grátis, sem conta).
- **Atualizações:** o Vision pergunta ao GitHub o número da versão mais recente a cada
  poucas horas. Desligue com `auto_update = false`.
- Nada mais passa pela internet. O histórico da área de transferência e a lista de arquivos ficam só na memória.

## Como é feito

| Caminho | O que faz |
| --- | --- |
| [`ui/`](ui) | A aparência de tudo, em [Slint](https://slint.dev): layout, animações, cores do tema |
| [`src/island.rs`](src/island.rs), [`src/dock.rs`](src/dock.rs), [`src/menu.rs`](src/menu.rs) | As três janelas e o que os botões delas fazem |
| [`src/windows_api/`](src/windows_api) | O único código que fala direto com o Windows; todo o código `unsafe` fica aqui |
| [`src/updater.rs`](src/updater.rs) | Instala novas versões a partir do GitHub |

O mapa completo está em [CONTRIBUTING.md](CONTRIBUTING.md). As imagens acima são desenhadas
pelo comando `vision.exe screenshots docs/screenshots`, com dados de exemplo, então dá para
atualizá-las depois de qualquer mudança no visual.

## Próximos passos

- [x] Ilha com abas: início, música, timer, Claude, arquivos, área de transferência
- [x] Dock com ícones reais, widgets, arrastar para organizar e fixar
- [x] Status e uso do Claude Code
- [x] Menu do Vision, temas, iniciar com o Windows, detecção de tela cheia, atualizações automáticas
- [ ] Mais widgets: notas, capturas de tela, conta-gotas de cores, contagem regressiva para uma data
- [ ] Vários monitores
- [ ] Fundo desfocado no dock

## Contribuir

Veja o [CONTRIBUTING.md](CONTRIBUTING.md) (em inglês). O código foi escrito para ser lido: se
alguma parte for difícil de entender, isso é um bug, então abra uma issue.

Para publicar uma versão, mude o `version` no `Cargo.toml` e envie uma tag com o mesmo número
(`git tag v0.2.0 && git push origin v0.2.0`). O GitHub compila o `vision.exe` e anexa à
versão; as cópias do Vision em uso instalam ela em poucas horas.

## Licença

[MIT](LICENSE). O Vision não tem ligação com a Apple nem com a Anthropic.
