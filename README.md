# YouTube Local (Rust)

Aplicativo desktop **standalone** para buscar, baixar, organizar e assistir
vídeos do YouTube **offline, sem anúncios**. Reimplementa em Rust nativo o que
os projetos legados `youtube-local` (backend Flask + yt-dlp/ffmpeg) e
`youtube-local-ui` (React/Vite/Chakra) faziam, sem Python, Node, navegador ou
servidor local em tempo de execução.

- **Interface**: `egui`/`eframe` (OpenGL), tema escuro inspirado no YouTube.
- **Player**: `libmpv` carregada dinamicamente, com renderização por software
  (`MPV_RENDER_API_TYPE_SW`) para uma textura da UI — reprodução real, com
  controles próprios e atalhos de teclado.
- **Busca e download**: `yt-dlp` + `ffmpeg`, com `deno` como runtime JS quando
  disponível. A busca usa `ytsearch` (12 resultados), **sem chave de API**.
- **Distribuição**: AppImage (Linux x86_64), zip portátil (Windows x64) e
  `.app` + `.dmg` (macOS), todos com os runtimes embutidos no pacote.

## Funcionalidades

- **Biblioteca local** em grade de cartões com miniatura, título, canal,
  duração e selo "Offline". Miniaturas da biblioteca vêm dos arquivos locais
  (funciona sem internet); se faltar miniatura, um marcador é desenhado.
- **Busca** por texto (Enter, botão "Buscar" ou `/`) com cartões de resultado
  que mostram miniatura remota (baixada em segundo plano e cacheada), duração
  e ações "Baixar" / "Assistir" / "Baixando…" / cancelar.
- **URL direta**: cole um link do YouTube no campo de busca ou use
  **Colar URL** (lê a área de transferência). Formatos aceitos: `watch?v=`,
  `youtu.be/`, `shorts/`, `embed/`, `live/`, `/v/`, `youtube-nocookie.com` e
  domínios `m.`/`music.`. Se o vídeo já está na biblioteca, abre o player
  direto; texto que não é URL vai para o campo de busca com um aviso.
- **Download** em segundo plano com progresso ao vivo (porcentagem, tamanho,
  velocidade), fila com múltiplos downloads simultâneos, possibilidade de
  cancelar e aviso de erro (ferramenta ausente, vídeo indisponível etc.).
  Ao terminar, o player abre automaticamente o vídeo baixado.
- **Qualidade de download** escolhida no cabeçalho (seletor "Qualidade") com
  **teto de resolução**: "Melhor disponível" (padrão), 1080p, 720p, 480p ou 360p.
  A escolha é persistida (`video_quality` no `config.json`) e aplicada aos
  próximos downloads; se o vídeo não tiver exatamente a resolução escolhida,
  o yt-dlp pega a melhor opção disponível abaixo do teto (ou a melhor existente).
- **Player** com canvas em destaque: proporção do vídeo, clique
  para pausar/retomar, barra de progresso com prévia ao arrastar, botão
  circular play/pause/replay, silenciar, controle de volume, overlay de
  replay no fim e mensagens de carregando/erro.
  Atalhos: `Espaço` pausa/retoma, `←`/`→` voltam/avançam 5 s, `M` silencia,
  `F` alterna a tela cheia, `Esc` sai da tela cheia ou volta para a biblioteca.
- **Tela cheia**: o botão "Tela cheia" (ou `F`) coloca a janela em fullscreen
  real, esconde o cabeçalho do app e usa fundo preto, mantendo os controles no
  rodapé. Após 3 s sem interação, os controles desaparecem com fade out; mover
  o mouse ou pressionar qualquer tecla os revela gradualmente em 1 s. Teclas de
  atalho continuam executando a ação imediatamente, sem aguardar a animação.
  `Esc`, `F` ou "Sair da tela cheia" retornam ao player normal.
- **Exclusão** com confirmação inline no cartão (Cancelar/Excluir), parando o
  player antes de apagar para não travar arquivos no Windows.
- **Importação de pasta legada**: copia para a biblioteca os arquivos do app
  antigo (`<id>.mp4`, `<id>.info.json`, miniaturas `<id>.*`) sem modificar os
  originais. Também aceita pastas já no formato gerenciado (`<id>/<id>.<ext>`).
- **Pastas escolhidas dentro do app**: seletor de pastas próprio em egui (sem
  GTK/portal), usado em "Importar pasta legada" e "Pasta da biblioteca…".

## Como usar

### Linux (AppImage)

```bash
chmod +x youtube-local-0.1.0-x86_64.AppImage
./youtube-local-0.1.0-x86_64.AppImage
```

O AppImage embute o binário, `yt-dlp`, `ffmpeg` estático, `deno` e
`libmpv.so.2` com suas dependências não-sistêmicas (`usr/lib`). Se o sistema
não tiver FUSE instalado, rode com `--appimage-extract-and-run`.

### Windows (zip portátil)

1. Extraia `youtube-local-0.1.0-windows-x64.zip` para uma pasta gravável.
2. Execute `youtube-local.exe`. O pacote contém:
   `youtube-local.exe`, `portable.txt`, `runtime\bin\{yt-dlp.exe, ffmpeg.exe,
   deno.exe, mpv-2.dll}` e `LEIA-ME.txt`.
3. Com `portable.txt`, todos os dados ficam em `data\` ao lado do executável.
   Sem ele (e sem a pasta `data\`), os dados vão para `%APPDATA%\YouTubeLocal`.

### macOS (`YouTube Local.app` / `.dmg`)

Abra o `.dmg`, arraste o `YouTube Local.app` para Aplicativos e execute. O
bundle contém `Contents/MacOS/youtube-local` e
`Contents/Resources/runtime/{bin,lib}` com `yt-dlp`, `ffmpeg`, `deno`,
`libmpv.2.dylib` e dependências. O ícone é adicionado ao Dock.

> Os pacotes não são assinados/notarizados. Se o Gatekeeper bloquear, use
> clique-direito → Abrir (ou `xattr -dr com.apple.quarantine "/Applications/YouTube Local.app"`).

## Onde ficam os dados

| Sistema | Pasta de dados padrão |
| --- | --- |
| Linux | `$XDG_DATA_HOME/youtube-local` ou `~/.local/share/youtube-local` |
| macOS | `~/Library/Application Support/YouTubeLocal` |
| Windows | `%APPDATA%\YouTubeLocal` |
| Windows portátil | `data\` ao lado do `youtube-local.exe` (se `portable.txt` ou `data\` existirem) |

Dentro da pasta de dados ficam `config.json` (opcional), `library/`
(biblioteca padrão) e `.staging/` (downloads em andamento; removida após a
publicação atômica). A biblioteca usa cartões `<id>/<id>.<ext>` (mais
`.info.json` e miniatura `<id>.*`) e aceita também o formato plano legado na
raiz.

> **`config.json`**: além de `library_dir`, guarda `video_quality` com a
> qualidade padrão dos downloads (valores: `Best`, `P1080`, `P720`, `P480`,
> `P360`; ausente = `Best`).

### Variáveis de ambiente

| Variável | Efeito |
| --- | --- |
| `YOUTUBE_LOCAL_DATA_DIR` | Sobrescreve a pasta de dados (configuração + biblioteca padrão). Tem precedência sobre tudo. |
| `YOUTUBE_LOCAL_RUNTIME_DIR` | Pasta `runtime` alternativa; contém `bin/` e `lib/`. |
| `YOUTUBE_LOCAL_YTDLP` | Caminho explícito do `yt-dlp`. |
| `YOUTUBE_LOCAL_FFMPEG` | Caminho explícito do `ffmpeg`. |
| `YOUTUBE_LOCAL_DENO` | Caminho explícito do `deno`. |
| `YOUTUBE_LOCAL_LIBMPV` | Caminho explícito da biblioteca `libmpv` (`libmpv.so.2`, `mpv-2.dll` ou `libmpv.2.dylib`). |

Ordem de descoberta dos runtimes: variáveis de ambiente acima → `runtime/bin`
relativo ao executável (layout Linux/Windows) → `../lib/youtube-local/runtime`
→ `../Resources/runtime` (bundle macOS) → `PATH`. O `libmpv` é procurado em
`runtime/lib`, `runtime/bin`, `runtime`, `exe/lib`, `exe/../lib`, além da
variável específica.

## Compilar e testar a partir do código

Pré-requisitos: Rust estável (edition 2021; `eframe 0.31` exige um toolchain
recente) e, para uso em desenvolvimento, `yt-dlp`, `ffmpeg`, `deno` (opcional)
e `libmpv.so.2` no sistema (mpv ≥ 0.36) — ou defina as variáveis de ambiente.

```bash
cd youtube-local-rs
cargo test            # 27 testes unitários (domínio, biblioteca, config, downloader, search, runtime, ui)
cargo run --release   # executa usando os runtimes do sistema/PATH
cargo build --release
```

Não há dependência de `glib`/`gtk` para executar: a janela usa `winit` +
`glow` (X11 ou Wayland) e o seletor de pastas é interno. A área de
transferência usa `arboard` (com suporte a Wayland via `wayland-data-control`,
com fallback para X11).

No Linux, o sistema precisa de OpenGL (Mesa ou driver proprietário) e das
bibliotecas de áudio usuais para a `libmpv` do sistema (PulseAudio/PipeWire,
ALSA). Os pacotes standalone já levam `libmpv.so.2` e suas dependências não
sistêmicas.

## Empacotamento

Os scripts ficam em `packaging/` e geram tudo em `packaging/out/`:

| Script | Resultado |
| --- | --- |
| `packaging/linux/build-appimage.sh` | `youtube-local-<versao>-x86_64.AppImage` |
| `packaging/windows/build-portable-zip.ps1` | `youtube-local-<versao>-windows-x64.zip` |
| `packaging/macos/build-app.sh` | `YouTube Local.app`, `youtube-local-<versao>-macos-<arch>.zip` e `.dmg` |

Detalhes:

- **Linux**: compile em uma máquina com `libmpv.so.2` (o script usa
  `ldconfig -p` ou `YOUTUBE_LOCAL_LIBMPV`), `ldconfig`/`ldd`, `python3`, `tar`,
  `xz` e `unzip`. Baixa `yt-dlp_linux`, `ffmpeg` estático (BtbN/FFmpeg-Builds),
  `deno` e `appimagetool` (cache em `packaging/.cache/`; os binários podem ser
  trocados via `YTDLP_BIN`, `FFMPEG_BIN`, `DENO_BIN`). O arquivo do FFmpeg é
  validado como `tar.xz` antes da extração. As bibliotecas
  não-sistêmicas da `libmpv.so.2` são copiadas por `packaging/linux/bundle-libs.sh`
  (glibc, drivers gráficos, servidores de áudio e stack desktop ficam por conta
  do sistema hospedeiro).
- **Windows**: rode o `.ps1` em Windows x64 com Rust instalado. Ele compila a
  release, baixa `yt-dlp.exe`, `ffmpeg.exe` (gyan.dev essentials), `deno.exe`
  e o `mpv-2.dll` do release oficial `mpv-winbuild-cmake` (variante x86_64
  padrão, sem v3), monta o diretório portátil e compacta em zip.
- **macOS**: rode no macOS (x86_64 ou Apple Silicon) com Xcode CLT,
  Homebrew, `python3` e `unzip`. O script instala `deno` e `mpv` via
  Homebrew se faltarem, baixa um `ffmpeg` estático por arquitetura e
  `yt-dlp_macos`, reescreve os nomes de
  instalação das dylibs para `@loader_path` com `install_name_tool`, aplica
  assinatura ad-hoc (`codesign -s -`), gera o ícone `.icns` a partir de
  `packaging/icon.py` e cria `.app`, `.zip` e `.dmg` (`hdiutil`).

O workflow `.github/workflows/release.yml` executa os três scripts em
runners nativos (`ubuntu-24.04`, `windows-latest`, `macos-15-intel`) — em
`workflow_dispatch` ou tags `v*` — e publica os artefatos em um GitHub Release
quando a execução vem de uma tag.

## Arquitetura

```
src/
  main.rs        ponto de entrada, ícone da janela, flags --help/--version, eframe
  domain.rs      Video, SearchResult, validação de id e URLs do YouTube, formatação
  config.rs      data_root() por SO/modo portátil, config.json atômico, pasta da biblioteca, qualidade padrão
  runtime.rs     descoberta de yt-dlp/ffmpeg/deno/libmpv (embutidos ou externos)
  library.rs     índice da biblioteca, staging, publicação atômica, exclusão, importação legada
  downloader.rs  execução do yt-dlp em thread, progresso via template, cancelamento, seletor de qualidade (teto)
  search.rs      yt-dlp ytsearch (12 resultados) em thread, parse dos itens
  thumbnails.rs  store de texturas egui com download/cache e recorte "cover"
  player.rs      wrapper seguro de libmpv (dlopen via libloading), render SW, comandos
  ui/
    theme.rs       paleta, botões, ícones vetoriais (play/pause/volume/marca), textos
    mod.rs         estado do App, eventos/canais, ações (buscar, baixar, abrir, excluir...)
    home.rs        cabeçalho, downloads ativos, resultados de busca, biblioteca
    player_view.rs tela do player, canvas, barra de seek, controles e atalhos
    browser.rs     seletor de pastas interno (importação e pasta da biblioteca)
```

Decisões relevantes:

- O download roda no diretório `.staging/` da biblioteca e só é publicado
  (rename atômico para `library/<id>/`) quando o `yt-dlp` termina com sucesso;
  o `.info.json` e a miniatura são reaproveitados para o cartão e o player.
- O callback de render da `libmpv` apenas sinaliza uma flag atômica; a thread
  da UI chama `render_if_needed` a cada frame e atualiza a textura egui.
- A interface não usa `rfd`/GTK de propósito, para manter o binário
  independente de toolkits do sistema e funcionar igual nos três pacotes.
- Erros de runtime viram avisos na própria janela (com botão "Fechar"), em vez
  de diálogos nativos.

## Limitações conhecidas

- Buscar e baixar exigem conexão com a internet; a reprodução de vídeos já
  baixados é totalmente offline.
- Vídeos com DRM, restritos por idade/login ou indisponíveis publicamente não
  são suportados (o yt-dlp reporta o erro, exibido na janela).
- A busca depende do `ytsearch` do yt-dlp (sem chave da YouTube Data API), então
  a quantidade/ordem dos resultados pode variar com o tempo.
- O AppImage é x86_64 e requer um sistema com FUSE (ou
  `--appimage-extract-and-run`) e OpenGL.
- O pacote macOS não é notarizado; o Windows não tem instalador (é portátil
  por design).
- O título do player não é editável, e a biblioteca não tem reprodução em
  sequência/playlist — recursos fora do escopo dos projetos legados.

## Referências aos projetos legados

- `youtube-local/backend.py`: download com yt-dlp/ffmpeg, galeria, player
  HTML5, exclusão e importação — usados como referência de comportamento.
- `youtube-local-ui/src`: tema, cabeçalho, busca/grid e cartões — usados como
  referência visual/UX.
